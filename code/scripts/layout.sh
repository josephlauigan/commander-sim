# Shared layout rule: resolve the input before inspecting its children; never resolve data itself.
layout_code_root() {
  [ -n "$1" ] || return 1
  local_path=$(CDPATH= cd -P -- "$1" 2>/dev/null && pwd) || local_path=$1
  if [ -d "$local_path/code/data" ]; then local_path=$local_path/code; fi
  printf '%s\n' "$local_path"
}
layout_is_split() {
  # a folder named code with decklists/ beside it is the split checkout's code root: a stray code/audit must not flip it
  case "$1" in */code) [ -d "$(dirname "$1")/decklists" ] ;; *) return 1 ;; esac
}
layout_is_flat() {
  ! layout_is_split "$1" || return 1
  [ -d "$1/decklists" ] || [ -d "$1/audit" ] || [ -d "$1/documents" ]
}
layout_repo_root() {
  layout_c=$(layout_code_root "$1") || return 1
  if layout_is_flat "$layout_c"; then printf '%s\n' "$layout_c"; else dirname "$layout_c"; fi
}
layout_sibling() {
  layout_c=$(layout_code_root "$1") || return 1
  if ! layout_is_split "$layout_c" && { [ -d "$layout_c/$2" ] || { [ "$2" = audit ] && layout_is_flat "$layout_c"; }; }; then printf '%s/%s\n' "$layout_c" "$2"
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
