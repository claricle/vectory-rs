# frozen_string_literal: true

require "yaml"

workflow = YAML.safe_load_file(File.expand_path("../workflows/ci.yml", __dir__))
commands = workflow.fetch("jobs").fetch("test").fetch("steps").map { |step| step["run"] }
serde_command = "cargo test -p vectory-vim --features serde --test model"

abort "The test job must run the serde model specs" unless commands.include?(serde_command)
