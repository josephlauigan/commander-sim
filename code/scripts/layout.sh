# Shared layout rule: resolve the input before inspecting its children; never resolve data itself.
layout_code_root() {
  local_path=$(CDPATH= cd -P -- "$1" 2>/dev/null && pwd) || local_path=$1
  if [ -d "$local_path/code/data" ]; then local_path=$local_path/code; fi
  printf '%s\n' "$local_path"
}
layout_repo_root() {
  layout_c=$(layout_code_root "$1")
  if [ -d "$layout_c/decklists" ]; then printf '%s\n' "$layout_c"; else dirname "$layout_c"; fi
}
layout_sibling() {
  layout_c=$(layout_code_root "$1")
  if [ -d "$layout_c/$2" ]; then printf '%s/%s\n' "$layout_c" "$2"
  elif [ "$2" = audit ]; then printf '%s/documents/audit\n' "$(dirname "$layout_c")"
  else printf '%s/%s\n' "$(dirname "$layout_c")" "$2"; fi
}
layout_discover() {
  layout_start=$(CDPATH= cd -P -- "$1" && pwd) || return
  while :; do
    if [ -d "$layout_start/code/data" ] || [ -d "$layout_start/data" ]; then layout_code_root "$layout_start"; return; fi
    [ "$layout_start" != / ] || return 1
    layout_start=$(dirname "$layout_start")
  done
}
