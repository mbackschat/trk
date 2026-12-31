# Run with brew ruby: what Homebrew itself takes from the formula on each platform. Installs nothing.
require "formula"
require "json"

path = Pathname(ARGV.fetch(0))
platforms = { "macos arm" => [:monterey, :arm], "macos intel" => [:monterey, :intel],
              "linux intel" => [:linux, :intel], "linux arm" => [:linux, :arm] }
result = platforms.to_h do |name, (os, arch)|
  Homebrew::SimulateSystem.with(os:, arch:) do
    Object.send(:remove_const, :Trk) if Object.const_defined?(:Trk, false)
    load path.to_s
    spec = Trk.stable
    [name, { "url" => spec.url, "sha256" => spec.checksum.hexdigest, "version" => spec.version.to_s,
             "requires" => spec.requirements.map { |r| "arch #{r.arch}" }, "dependencies" => spec.declared_deps.map(&:name) }]
  end
end
puts JSON.generate(result)
