# Fixed inert metadata-only RubyGems archive witness. No package build,
# install, arbitrary Gemfile, extension or network is introduced.
require "base64"
require "digest"
require "fileutils"
require "json"
require "open3"
require "rubygems"
require "rubygems/package"
require "stringio"
require "yaml"
require "zlib"

$fixture_stage = "runtime_preflight"
def fixture_failure(reason, status = 1)
  safe = /\A[a-z0-9_]{1,64}\z/
  stage = $fixture_stage.to_s
  stage = "ruby_fixture" unless safe.match?(stage)
  reason = reason.to_s.tr(" ", "_")
  reason = "fixture_failure" unless safe.match?(reason)
  status = 1 unless status.is_a?(Integer) && status.between?(1, 255)
  report = {"fixture_failure_stage"=>stage,"fixture_failure_reason"=>reason,
            "fixture_failure_status"=>status}
  if defined?($fixture_bundler_version) && $fixture_bundler_version
    report["fixture_bundler_version"] = $fixture_bundler_version
  end
  puts JSON.generate(report)
  exit status
end

def bundle_reason(stderr)
  case stderr
  when /Unknown switches|unknown option|invalid option/i then "bundle_option_unsupported"
  when /could not find|could not locate|not found in locally installed|cached gem/i then "local_cache_unavailable"
  when /frozen|deployment mode/i then "frozen_lock_behavior"
  when /checksum/i then "checksum_reported"
  when /permission denied|read-only file system/i then "fixture_write_unavailable"
  when /failed to open|invalid gem|format error/i then "metadata_archive_unavailable"
  when /network|offline|could not reach host/i then "offline_source_unavailable"
  else "bundle_lock_failed"
  end
end

fixture_failure("uid") unless Process.uid == 65534 && Process.gid == 65534
fixture_failure("home") unless ENV["HOME"] == "/tmp"
status = File.read("/proc/self/status")
fixture_failure("caps") unless status.lines.any? { |line| line.match?(/^CapEff:\s+0+\s*$/) }
fixture_failure("nnp") unless status.lines.any? { |line| line.match?(/^NoNewPrivs:\s+1\s*$/) }
interfaces = File.readlines("/proc/net/dev").drop(2).map { |line| line.split(":", 2).first.strip }
fixture_failure("net") unless interfaces == ["lo"] && File.readlines("/proc/net/route").size == 1
mounts = File.readlines("/proc/mounts").map { |line| line.split }
fixture_failure("root") unless mounts.any? { |row| row[1] == "/" && row[3].split(",").include?("ro") }
fixture_failure("tmp") unless mounts.any? { |row| row[1] == "/tmp" && row[2] == "tmpfs" && %w[rw nodev nosuid noexec].all? { |flag| row[3].split(",").include?(flag) } }
fixture_failure("env") unless ENV.keys.sort == %w[HOME PATH SOURCE_DATE_EPOCH]
NAME = "renovo-bundler-leaf"
RETAINED = "renovo-bundler-retained"
FIXED_DATE = Time.utc(2026, 12, 1)

def require_equal(actual, expected, label)
  fixture_failure(label) unless actual == expected
end

def pack_tar(files)
  data = StringIO.new("".b)
  Gem::Package::TarWriter.new(data) do |tar|
    files.each do |name, raw|
      tar.add_file_simple(name, 0o644, raw.bytesize) { |stream| stream.write(raw) }
    end
  end
  data.string
end

def gzip(raw)
  data = StringIO.new("".b)
  Zlib::GzipWriter.wrap(data) do |stream|
    stream.mtime = 0
    stream.write(raw)
  end
  data.string
end

def metadata_archive(name, version)
  spec = Gem::Specification.new do |row|
    row.name = name
    row.version = version
    row.summary = "Inert metadata-only fixture"
    row.authors = ["Fixture"]
    row.license = "MIT"
    row.date = FIXED_DATE
    row.files = []
    row.require_paths = []
  end
  # Synthesize the standard archive directly from metadata and an empty
  # data tar; no Gem::Package.build, gem build, install or package code.
  files = {"metadata.gz" => gzip(spec.to_yaml), "data.tar.gz" => gzip(pack_tar({}))}
  checksums = {
    "SHA256" => files.transform_values { |bytes| Digest::SHA256.hexdigest(bytes) },
    "SHA512" => files.transform_values { |bytes| Digest::SHA512.hexdigest(bytes) }
  }
  files["checksums.yaml.gz"] = gzip(YAML.dump(checksums))
  pack_tar(files)
end

$fixture_stage = "metadata_archive_assembly"
begin
  PACKAGES = [[NAME, "1.0.0"], [NAME, "1.1.0"], [RETAINED, "2.0.0"]].to_h do |name, version|
    [[name, version], metadata_archive(name, version)]
  end
rescue StandardError
  fixture_failure("ruby_exception")
end

def cache(root, name, version)
  filename = File.join(root, "vendor", "cache", "#{name}-#{version}.gem")
  FileUtils.mkdir_p(File.dirname(filename))
  raw = PACKAGES.fetch([name, version])
  File.binwrite(filename, raw)
  $fixture_stage = "metadata_archive_verify"
  gem = Gem::Package.new(filename)
  gem.verify
  spec = gem.spec
  require_equal(spec.name, name, "archive name")
  require_equal(spec.version.to_s, version, "archive version")
  fixture_failure("unexpected gem content") unless spec.files.empty? && spec.extensions.empty? &&
    spec.dependencies.empty? && spec.executables.empty?
  raw
end

def manifest(pin)
  "source 'https://rubygems.org'\ngem '#{NAME}', '#{pin}'\ngem '#{RETAINED}', '2.0.0'\n"
end

def lock(root, tag, *args, frozen: false)
  home = File.join(root, "home-#{tag}")
  FileUtils.mkdir_p(home)
  env = {
    "PATH" => ENV.fetch("PATH"), "HOME" => home,
    "BUNDLE_USER_HOME" => File.join(home, "bundle"),
    "BUNDLE_APP_CONFIG" => File.join(home, "config"),
    "BUNDLE_CACHE_PATH" => File.join(root, "vendor", "cache"),
    "BUNDLE_DISABLE_SHARED_GEMS" => "true",
    "BUNDLE_FROZEN" => frozen ? "true" : "false",
    "SOURCE_DATE_EPOCH" => ENV.fetch("SOURCE_DATE_EPOCH"),
  }
  stdout, stderr, result = Open3.capture3(env, "bundle", "lock", "--local", "--add-checksums", *args,
                                         chdir: root, unsetenv_others: true, stdin_data: "")
  fixture_failure("unexpected output size") if stdout.bytesize + stderr.bytesize > 65536
  [result.exitstatus, stderr]
end

def success(result, _label)
  fixture_failure(bundle_reason(result[1]), result[0]) unless result[0] == 0
end

def section(lines, heading)
  start = lines.index(heading)
  fixture_failure("lock_section_missing") if start.nil?
  lines.drop(start + 1).take_while { |line| !line.empty? }
end

def observe(root, pin, selected)
  raw = File.binread(File.join(root, "Gemfile.lock"))
  fixture_failure("lock format") unless raw.valid_encoding? && raw.end_with?("\n") && !raw.include?("\r")
  lines = raw.lines(chomp: true)
  specs = section(lines, "GEM")
  require_equal(specs, ["  remote: https://rubygems.org/", "  specs:",
                        "    #{NAME} (#{selected})", "    #{RETAINED} (2.0.0)"], "specs")
  dependencies = section(lines, "DEPENDENCIES")
  selected_constraint = pin.start_with?("~>") ? pin : "= #{pin}"
  require_equal(dependencies, ["  #{NAME} (#{selected_constraint})", "  #{RETAINED} (= 2.0.0)"], "requirements")
  checksums = section(lines, "CHECKSUMS")
  expected_hashes = [[NAME, selected], [RETAINED, "2.0.0"]].map do |name, version|
    raw_archive=PACKAGES.fetch([name, version])
    "  #{name} (#{version}) sha256=#{Digest::SHA256.hexdigest(raw_archive)}"
  end
  require_equal(checksums, expected_hashes, "archive checksums")
  fixture_failure("installed gems") if File.exist?(File.join(root, "vendor", "bundle"))
  raw
end

def run_case(mode)
  root = "/tmp/#{mode}"
  FileUtils.mkdir_p(root)
  path = File.join(root, "Gemfile")
  lock_path = File.join(root, "Gemfile.lock")
  old_pin = mode == "paired" ? "1.0.0" : "~> 1.0"
  new_pin = mode == "paired" ? "1.1.0" : old_pin
  before_manifest = manifest(old_pin)
  after_manifest = manifest(new_pin)
  File.write(path, before_manifest)
  cache(root, NAME, "1.0.0")
  cache(root, RETAINED, "2.0.0")
  $fixture_stage = "#{mode}_before_lock"
  success(lock(root, "before"), "before lock")
  $fixture_stage = "#{mode}_before_observe"
  before = observe(root, old_pin, "1.0.0")
  require_equal(File.read(path), before_manifest, "old manifest")
  cache(root, NAME, "1.1.0")
  File.write(path, after_manifest)
  stale_status = nil
  stale_preserved = nil
  if mode == "paired"
    $fixture_stage = "#{mode}_stale_lock"
    stale_status = lock(root, "stale", frozen: true).first
    stale_preserved = File.binread(lock_path) == before
    require_equal(File.read(path), after_manifest, "stale manifest")
    # Observe tool behavior rather than silently assuming the lock-only
    # command's frozen contract. Restore test fixture bytes if it changed.
    File.binwrite(lock_path, before)
  end
  $fixture_stage = "#{mode}_after_lock"
  success(lock(root, "after", "--update", NAME), "target lock")
  $fixture_stage = "#{mode}_after_observe"
  after = observe(root, new_pin, "1.1.0")
  fixture_failure("unchanged lock") if before == after
  require_equal(File.read(path), after_manifest, "target manifest")
  $fixture_stage = "#{mode}_repeat_lock"
  success(lock(root, "repeat", frozen: true), "repeat lock")
  require_equal(File.binread(lock_path), after, "repeat bytes")
  require_equal(File.read(path), after_manifest, "repeat manifest")
  {
    "old_manifest" => before_manifest, "new_manifest" => after_manifest, "before" => before, "after" => after,
    "stale_frozen_status" => stale_status, "stale_frozen_preserved" => stale_preserved, "repeat_same" => true
  }
end

begin
$fixture_stage = "bundler_version"
version, _stderr, result = Open3.capture3("bundle", "--version")
fixture_failure("bundler_version") unless result.success? && version.match?(/\ABundler version (?:2\.[6-9]|[3-4]\.\d+)\.\d+\s*\z/)
$fixture_bundler_version = version.strip.delete_prefix("Bundler version ")
archives = PACKAGES.map do |(name, version), raw|
  {"name" => name, "version" => version, "sha256" => Digest::SHA256.hexdigest(raw),
   "archive_base64" => Base64.strict_encode64(raw)}
end
puts JSON.generate({"ruby_version"=>RUBY_VERSION,"bundler_version"=>version.strip,
                    "paired"=>run_case("paired"),"maintenance"=>run_case("maintenance"),
                    "archives"=>archives,"network_requests"=>0,"installations"=>0,"package_builds"=>0})
rescue StandardError
  fixture_failure("ruby_exception")
end
