# walk golden layout data generator

`layout_golden_test.go` produces `tests/data/walk_golden.rs`: walk's
own `boxLayoutItems` output for the same scenario inputs as the
shared scenario table in `src/layout.rs`. The committed data is the
differential half of xui's layout tests
(`layout::tests::shared_table_matches_walk_goldens`).

The file must compile as part of `package walk` (`boxLayoutItems` and
the layout interfaces are unexported), but it lives here in xui, so it
is injected into a walk checkout with `go test -overlay` — nothing in
the walk tree is modified.

## Regenerating

From the xui repository root, with a walk checkout available. The
walk clone used for regeneration lives in `.tmp/walk-reference`
(gitignored — the walk repository is never committed to xui):

```sh
REPO="$PWD"
WALK="$REPO/.tmp/walk-reference"   # any clone of github.com/lpintes/walk

cat > .tmp/overlay.json <<EOF
{
  "Replace": {
    "$WALK/layout_golden_test.go": "$REPO/tools/layout_golden/layout_golden_test.go"
  }
}
EOF

(cd "$WALK" && XUI_GOLDEN_OUT="$REPO/tests/data/walk_golden.rs" \
    go test -overlay "$REPO/.tmp/overlay.json" -run TestLayoutGolden)
```

`.tmp/` is gitignored; it holds only scratch such as the overlay
file.

Keep `goldenCases()` in the generator in one-to-one sync with
`scenarios()` in `src/layout.rs` — the Rust test fails when either
side has a scenario the other lacks. After regenerating, run
`cargo test layout` and review the diff of `tests/data/walk_golden.rs`
before committing.
