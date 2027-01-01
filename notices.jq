# Keep distinct copyright notices even when the SPDX identifier is the same.
# Cargo metadata includes local paths, so emit only names, versions and texts.
def crate_label: "\(.name) \(.version)";

([.crates[].package.id] - [.licenses[].used_by[].crate.id]) as $missing
| if (.licenses | length) == 0 or ($missing | length) > 0 then
    error("Missing dependency licences: \($missing)")
  elif any(.licenses[]; (.text | test("\\S") | not) or
           (.source_path == null and .id != "Apache-2.0")) then
    error("Check missing licence texts and copyright notices in cargo-about output")
  else
    .licenses | sort_by(.id, .text)[] |
    "=== \(.name) (\(.id)) ===",
    ([.used_by[].crate | crate_label] | unique[]),
    "", .text, ""
  end
