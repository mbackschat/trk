#!/bin/bash
# Opens trk tui in tmux with the throwaway tracker of a small team, for somebody who does not know it. See docs/agent-tests.md.
# Use: scripts/screen_lab.sh NAME [COLUMNS ROWS], then target/screen-lab/NAME/see and .../press KEY... End: scripts/screen_lab.sh NAME end
set -euo pipefail
name=${1:?give it a name}
root="$(cd "$(dirname "$0")/.." && pwd)/target/screen-lab/$name"
tmux -L "trk-$name" kill-server 2>/dev/null || true
rm -rf "$root"
[ "${2:-}" = end ] && exit 0
mkdir -p "$root/shop"
# A copy, so that a new build does not change the program during a trial.
cp "$(command -v trk)" "$root/.trk"
cd "$root/shop"
# Nothing here reaches the trackers, the clipboard or the editor of whoever starts it.
export XDG_DATA_HOME="$root/.data" XDG_CONFIG_HOME="$root/.config" SSH_CONNECTION=x VISUAL=nano EDITOR=nano
unset CLAUDECODE CLAUDE_CODE_SESSION_ID AI_AGENT TRK_SESSION TRK_TRACKER
git init -q . && git config user.name sam && git config user.email sam@example.invalid
person() { TRK_MEMBER=sam TRK_AGENT='' "$root/.trk" "$@" >/dev/null; }
agent() { TRK_MEMBER=$1 TRK_AGENT=claude TRK_SESSION=$2 "$root/.trk" "${@:3}" >/dev/null; }
person init --key SHOP --backend sqlite --path "$root/.tracker.db"
person settings --add-member kim,lee
person milestone "Checkout works on phones"
person milestone "Accounts"
person label "Area: payments"
person label "Area: search"
python3 - > "$root/.plan.json" <<'P'
import json
TITLES = ["Pay button is hidden by the keyboard", "Address form loses its text", "Show shipping cost before login", "Export invoices as PDF",
          "Search finds no umlauts", "Log out on all devices", "Password reset mail arrives late", "Discount code is case sensitive",
          "Cart is empty after a restart", "Show tax per item", "Sort orders by date", "Receipts lack the currency", "Return a single item",
          "Gift wrapping", "Save a card", "Remove a saved card", "Retry a failed payment", "Show delivery date"]
IDEAS = ["faster images", "dark mode", "wish list", "newsletter", "reviews", "coupons", "map of stores"]
MILESTONES = {0: 1, 1: 1, 2: 1, 8: 1, 9: 1, 5: 2, 6: 2}
rows = []
for at, title in enumerate(TITLES):
    row = {"ref": f"a{at}", "title": title, "state": "todo" if at < 12 else "backlog", "priority": ["high", "medium", "low", "none"][at % 4]}
    if at in MILESTONES:
        row["milestone"] = f"M{MILESTONES[at]}"
    if at < 12:
        row["criteria"] = ["A test shows it", "It is described in the manual"]
    rows.append(row)
rows += [{"ref": f"b{at}", "title": f"Idea {at + 1}: {IDEAS[at % 7]}", "state": "backlog"} for at in range(30)]
print(json.dumps({"request": "lab", "issues": rows}))
P
person create-many "$root/.plan.json"
person set 9 --blocked-by 1
agent kim k1 next 1
agent kim k1 finish 1 "The button stays above the keyboard. Tested on two phones." --met 1,2
agent lee l1 next 2
agent lee l1 stuck 2 "Should the text survive a logout? I advise no, because of shared phones."
agent kim k2 next 3
agent kim k2 note 3 "The cost comes from the carrier" --next "Show it in the cart"
agent sam s1 next 4
agent sam s1 ask 4 "Which paper size?" --told "A4, and letter for the US"
person milestone "First sale"
person new "Open the shop" --milestone M3 --state done
agent kim k2 milestone M3 --propose "The first order was paid and arrived"
agent lee l2 next 12
agent lee l2 finish 12 "Receipts show EUR" --met 1,2
cat > "$root/see" <<S
#!/bin/bash
sleep 0.7
exec tmux -L "trk-$name" capture-pane -p
S
cat > "$root/press" <<S
#!/bin/bash
# Names such as Enter, Escape, Tab, Up, Space or C-u are keys, and anything else is typed as it stands.
for key in "\$@"; do
    case "\$key" in
        Enter|Escape|Tab|BTab|Up|Down|Left|Right|Space|PageUp|PageDown|Home|End|BSpace|C-?) tmux -L "trk-$name" send-keys "\$key" ;;
        *) tmux -L "trk-$name" send-keys -l -- "\$key" ;;
    esac
    sleep 0.15
done
exec "$root/see"
S
chmod +x "$root/see" "$root/press"
tmux -L "trk-$name" new-session -d -x "${2:-110}" -y "${3:-32}" "TRK_MEMBER=sam TRK_AGENT= '$root/.trk' tui"
# A key that arrives before the list is there would be lost.
for _ in $(seq 50); do "$root/see" | grep -q SHOP-2 && break; done
echo "$root/see"
echo "$root/press"
