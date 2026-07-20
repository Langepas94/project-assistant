#!/bin/zsh
set -euo pipefail

project_dir="${0:A:h:h}"
app_dir="$project_dir/target/macos/Project Assistant.app"
contents_dir="$app_dir/Contents"

cargo build --release --manifest-path "$project_dir/Cargo.toml"
mkdir -p "$contents_dir/MacOS" "$contents_dir/Resources"
cp "$project_dir/macos/Info.plist" "$contents_dir/Info.plist"
cp "$project_dir/macos/ProjectAssistantLauncher" "$contents_dir/MacOS/ProjectAssistantLauncher"
cp "$project_dir/target/release/project-assistant" "$contents_dir/Resources/project-assistant"
chmod 755 "$contents_dir/MacOS/ProjectAssistantLauncher" "$contents_dir/Resources/project-assistant"
codesign --force --deep --sign - "$app_dir"
print -r -- "$app_dir"
