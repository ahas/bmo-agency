-- The seeded check of a new commit after a return lets through work that changes no repository
-- (docs/store.md, 「Its seeds」); a row whose command is no longer the old seed's is the owner's and stays.
UPDATE "work_checks" SET "command" = $new$told() { printf '%s' "$BMO_CHECK_REPOSITORIES" | jq "$@"; }
told -e 'all(.[]; .judged == null) or any(.[]; .changed and .judged != .commit)' >/dev/null && exit 0
told -e 'any(.[]; .changed) | not' >/dev/null || exit 1
told -r '.[] | select(.judged != null) | [.path, .judged, .main] | @tsv' | {
  tab=$(printf '\t')
  while IFS="$tab" read -r path judged main; do
    git -C "$path" merge-base --is-ancestor "$judged" "$main" || exit 1
  done
}$new$,
  "updated_at" = (EXTRACT(EPOCH FROM clock_timestamp()) * 1000)::BIGINT
  WHERE "name" = 'new-commit' AND "command" = $old$printf '%s' "$BMO_CHECK_REPOSITORIES" | jq -e 'all(.[]; .judged == null) or any(.[]; .changed and .judged != .commit)' >/dev/null$old$;
