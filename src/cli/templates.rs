//! `trk template`, `docs/specs/creation.md#templates`.
use super::{
    Exit,
    issues::{READ, current},
    reading,
    session::Session,
    text,
};
use crate::rules::{self, Template, Tracker};
use clap::Args;
use serde_json::{Value, json};

#[derive(Args)]
#[command(after_help = r#"Example:
  echo '{"issue":{"labels":["Bug"],"criteria":["A test fails without the fix"]},"require":["Component","priority"],
  "questions":[{"name":"Steps","required":true},{"name":"Browser","kind":"choice","options":["Chrome","Safari"]}],
  "sub_issues":[{"title":"Write the release note"}]}' | trk template bug --define -
  trk new "Export fails" --template bug --label Desktop --priority high --answer "Steps=Open it twice"

issue and sub_issues take the fields of trk create-many. A question is text, choice, checkbox or date.
Change one: trk template bug --json > bug.json, edit it, then --define bug.json."#)]
pub struct Templates {
    /// Show what this one sets and asks for
    name: Option<String>,
    /// Store the JSON of this file as the template. - reads standard input
    #[arg(long, value_name = "PATH", requires = "name", conflicts_with_all = ["remove", "json"])]
    define: Option<String>,
    /// Issues made from it stay as they are
    #[arg(long, requires = "name", conflicts_with = "json")]
    remove: bool,
    /// Its definition, or all of them
    #[arg(long)]
    json: bool,
}

impl Templates {
    pub fn run(self) -> Result<String, Exit> {
        let definition = match &self.define {
            Some(path) => {
                let read = if path == "-" { text(Some("-".into()), None) } else { text(None, Some(path.into())) }?;
                Some(Template::read(&read.unwrap_or_default())?)
            }
            None => None,
        };
        let mut s = Session::open()?;
        if let Some(name) = self.name.as_ref().filter(|_| definition.is_some() || self.remove) {
            let tracker = s.change(|copy, context| rules::define_template(copy, context, name, definition.as_ref()), |_| "template".into())?;
            return Ok(if self.remove { format!("no template {name}. Issues made from it stay as they are") } else { describe(&tracker, name)? });
        }
        let age = s.refresh(READ)?;
        let tracker = s.tracker()?;
        if self.json {
            current(&age)?;
            return Ok(match &self.name {
                Some(name) => serde_json::to_string_pretty(&tracker.template(name)?.1),
                None => serde_json::to_string(&json!(tracker.templates().collect::<std::collections::BTreeMap<_, _>>())),
            }
            .expect("only texts and numbers"));
        }
        if let Some(name) = &self.name {
            return Ok(age + &reading::Reader::here().map_or_else(|| describe(&tracker, name), |reader| for_a_person(&reader, &tracker, name))?);
        }
        let line = |(name, template): (&String, &Template)| {
            let asks = template.require.iter().chain(template.questions.iter().map(|q| &q.name)).cloned().collect::<Vec<_>>().join(", ");
            format!("{name}{}\n", if asks.is_empty() { String::new() } else { format!("  asks for {asks}") })
        };
        let out: String = tracker.templates().map(line).collect();
        Ok(age + &if out.is_empty() { "no templates. trk template --help shows how to define one".into() } else { out })
    }
}

/// The same as [`describe`] with a heading for each part.
fn for_a_person(reader: &reading::Reader, tracker: &Tracker, wanted: &str) -> Result<String, Exit> {
    let (name, template) = tracker.template(wanted)?;
    let words = |value: &Value| match value {
        Value::String(text) => text.clone(),
        Value::Array(all) => all.iter().map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_owned)).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    };
    let asks = template
        .questions
        .iter()
        .map(|question| (question.name.clone(), format!("{}{}", question.wanted(), if question.required { "" } else { ", optional" })));
    let needs = template.require.iter().map(|wanted| (wanted.clone(), tracker.required(wanted).unwrap_or_else(|| "is gone. Correct the template".into())));
    let titles = template.sub_issues.iter().map(|row| (String::new(), json!(row).get("title").map(words).unwrap_or_default()));
    let lists = [
        ("Fills in", json!(template.issue).as_object().into_iter().flatten().map(|(field, value)| (field.clone(), words(value))).collect()),
        ("Needs from you", needs.collect()),
        ("Asks, answered with --answer \"NAME=TEXT\"", asks.collect()),
        ("Adds these sub-issues", titles.collect()),
    ];
    Ok(reader.plan(&format!("Template {name}"), &[("Version", template.version.to_string())], ("", ""), &lists))
}

/// Everything that whoever uses it has to know, so that the first attempt succeeds.
fn describe(tracker: &Tracker, wanted: &str) -> Result<String, Exit> {
    let (name, template) = tracker.template(wanted)?;
    let mut out = format!("{name}, version {}\n", template.version);
    let fields = serde_json::to_string(&template.issue).expect("only texts and numbers");
    if fields != "{}" {
        out += &format!("sets {fields}\n");
    }
    if !template.sub_issues.is_empty() {
        out += &format!("adds {} sub-issues\n", template.sub_issues.len());
    }
    for wanted in &template.require {
        out += &tracker.required(wanted).unwrap_or_else(|| format!("asks for {wanted}, which is gone. Correct the template"));
        out.push('\n');
    }
    for question in &template.questions {
        out += &format!("--answer \"{}=...\"  {}{}\n", question.name, question.wanted(), if question.required { "" } else { ", optional" });
    }
    Ok(out)
}
