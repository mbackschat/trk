# A stand-in for the few parts of Homebrew that trk.rb uses, so that the formula can be read for every
# platform and its install and test blocks can run in a throwaway folder. It is not Homebrew.
#
# ruby standin.rb FORMULA OS ARCH                      prints what that platform would get
# ruby standin.rb FORMULA OS ARCH PREFIX TESTPATH      run in the unpacked archive: installs, then tests
require "fileutils"
require "json"
require "pathname"

FORMULA, SYSTEM, ARCH, PREFIX, TESTPATH = ARGV

class Pathname
  def install(*files)
    mkpath
    files.flatten.each { |file| FileUtils.cp(file, self, preserve: true) }
  end
end

class Formula
  class << self
    attr_reader :facts, :checks

    def inherited(formula)
      super
      formula.instance_variable_set(:@facts, { "requires" => [] })
    end

    def desc(_) = nil
    def homepage(_) = nil
    def license(_) = nil
    def revision(_) = nil
    def uses_from_macos(*, **) = nil
    def url(address) = @facts["url"] = address
    def sha256(digest) = @facts["sha256"] = digest
    def depends_on(requirement) = @facts["requires"] << requirement.to_a.join(" ")
    def on_macos = (yield if SYSTEM == "macos")
    def on_linux = (yield if SYSTEM == "linux")
    def on_arm = (yield if ARCH == "arm")
    def on_intel = (yield if ARCH == "intel")
    def test(&block) = @checks = block
  end

  def version = self.class.facts["url"][%r{/trk-(\d+\.\d+\.\d+)-[^/]*\z}, 1]
  def prefix = Pathname(PREFIX)
  def bin = prefix/"bin"
  def man1 = prefix/"share/man/man1"
  def doc = prefix/"share/doc/trk"
  def testpath = Pathname(TESTPATH)

  def system(*command)
    Kernel.system(*command.map(&:to_s), out: File::NULL) || raise("failed: #{command.join(" ")}")
  end

  def shell_output(command)
    output = `#{command}`
    raise "failed: #{command}" unless $?.success?

    output
  end

  def assert_equal(expected, actual) = (expected == actual || raise("expected #{expected.inspect}, got #{actual.inspect}"))
  def assert_match(expected, actual) = (actual.include?(expected) || raise("expected #{expected.inspect} in #{actual.inspect}"))
  def assert_path_exists(path) = (path.exist? || raise("missing #{path}"))
end

load FORMULA
if PREFIX
  formula = Trk.new
  formula.install
  # Homebrew runs the test with an empty home.
  ENV["HOME"] = TESTPATH
  Dir.chdir(TESTPATH) { formula.instance_eval(&Trk.checks) }
else
  puts JSON.generate(Trk.facts.merge("version" => Trk.facts["url"] && Trk.new.version))
end
