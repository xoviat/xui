//go:build windows

// This file regenerates xui's committed golden layout data
// (tests/data/walk_golden.rs): walk's own boxLayoutItems output for
// the same scenario inputs as xui's shared scenario table in
// src/layout.rs. It is the differential half of xui's layout tests
// (independent assessment item 5).
//
// The file lives in xui but must compile as part of package walk
// (boxLayoutItems and the layout interfaces are unexported), so it is
// injected into a walk checkout with `go test -overlay` — see
// README.md in this directory. It is skipped when XUI_GOLDEN_OUT is
// not set, so a normal `go test` in the walk tree is unaffected.
package walk

import (
	"fmt"
	"os"
	"os/exec"
	"strings"
	"testing"

	"github.com/lpintes/walk/internal/win"
)

// goldenSpec is one item's forced input: the sizes xui's BoxItem
// carries, plus the flags, stretch factor and alignment the
// scenario table uses.
type goldenSpec struct {
	min, ideal, max Size
	flags           LayoutFlags
	stretch         int
	alignment       Alignment2D
}

// goldenCase mirrors one entry of xui's Scenario table.
type goldenCase struct {
	name        string
	items       []goldenSpec
	orientation Orientation
	bounds      Rectangle
	margins     Margins
	spacing     int
	alignment   Alignment2D
}

// goldenItem is a synthetic LayoutItem with forced sizes: it
// implements LayoutItem (via LayoutItemBase) and IdealSizer, but not
// HeightForWidther, matching xui's hfw-free leaves.
type goldenItem struct {
	LayoutItemBase
	ideal Size
	flags LayoutFlags
}

func (g *goldenItem) IdealSize() Size          { return g.ideal }
func (g *goldenItem) LayoutFlags() LayoutFlags { return g.flags }

// goldenContainer is the boxLayoutItems container: it returns each
// child's forced minimum directly, which is what xui's BoxItem.min
// holds for the same scenario.
type goldenContainer struct {
	ContainerLayoutItemBase
}

func (g *goldenContainer) MinSizeEffectiveForChild(child LayoutItem) Size {
	return child.AsLayoutItemBase().geometry.MinSize
}

func (g *goldenContainer) MinSize() Size            { return Size{} }
func (g *goldenContainer) MinSizeForSize(Size) Size { return Size{} }
func (g *goldenContainer) HeightForWidth(int) int   { return 0 }
func (g *goldenContainer) LayoutFlags() LayoutFlags { return 0 }
func (g *goldenContainer) PerformLayout() []LayoutResultItem { return nil }

func gspec(minW, minH, idealW, idealH int, flags LayoutFlags, stretch int, alignment Alignment2D) goldenSpec {
	return goldenSpec{
		min:       Size{Width: minW, Height: minH},
		ideal:     Size{Width: idealW, Height: idealH},
		flags:     flags,
		stretch:   stretch,
		alignment: alignment,
	}
}

// goldenCases mirrors xui's src/layout.rs scenario table one to one;
// keep the two in sync (xui's test asserts every scenario has a
// golden and vice versa).
func goldenCases() []goldenCase {
	defaultMargins := Margins{HNear: 9, VNear: 9, HFar: 9, VFar: 9}
	near := AlignHNearVNear

	return []goldenCase{
		{
			name: "vertical_box_near_aligned_items_start_at_top",
			items: []goldenSpec{
				gspec(50, 12, 50, 12, 0, 1, near),
				gspec(60, 20, 60, 20, 0, 1, near),
				gspec(40, 8, 40, 8, 0, 1, near),
			},
			orientation: Vertical,
			bounds:      Rectangle{Width: 200, Height: 300},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name: "vertical_box_greedy_child_takes_excess",
			items: []goldenSpec{
				gspec(50, 12, 50, 12, 0, 1, AlignHVDefault),
				gspec(50, 20, 50, 20, GrowableHorz|GrowableVert|GreedyVert, 1, AlignHVDefault),
			},
			orientation: Vertical,
			bounds:      Rectangle{Width: 200, Height: 300},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name: "horizontal_box_gives_extra_width_by_stretch_factor",
			items: []goldenSpec{
				gspec(40, 20, 40, 20, GrowableHorz, 1, AlignHVDefault),
				gspec(40, 20, 40, 20, GrowableHorz, 3, AlignHVDefault),
			},
			orientation: Horizontal,
			bounds:      Rectangle{Width: 400, Height: 100},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name:        "vertical_box_centers_default_aligned_child_in_cross_axis",
			items:       []goldenSpec{gspec(40, 20, 40, 20, 0, 1, AlignHVDefault)},
			orientation: Vertical,
			bounds:      Rectangle{Width: 200, Height: 100},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name:        "shrinkable_child_gives_up_width_when_space_is_short",
			items:       []goldenSpec{gspec(40, 20, 100, 20, ShrinkableHorz, 1, near)},
			orientation: Horizontal,
			bounds:      Rectangle{Width: 60, Height: 60},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name: "maximum_size_clamps_growth",
			items: []goldenSpec{
				{
					min: Size{Width: 40, Height: 20}, ideal: Size{Width: 40, Height: 20},
					max: Size{Width: 60}, flags: GrowableHorz, stretch: 1, alignment: near,
				},
				gspec(40, 20, 40, 20, GrowableHorz, 1, near),
			},
			orientation: Horizontal,
			bounds:      Rectangle{Width: 400, Height: 60},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name:        "empty_item_list_lays_out_nothing",
			items:       nil,
			orientation: Vertical,
			bounds:      Rectangle{Width: 100, Height: 100},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name:        "far_cross_axis_alignment_hugs_the_edge",
			items:       []goldenSpec{gspec(40, 20, 40, 20, 0, 1, AlignHFarVNear)},
			orientation: Vertical,
			bounds:      Rectangle{Width: 200, Height: 300},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHVDefault,
		},
		{
			name: "custom_margins_and_spacing_are_honored",
			items: []goldenSpec{
				gspec(40, 20, 40, 20, 0, 1, near),
				gspec(40, 20, 40, 20, 0, 1, near),
			},
			orientation: Horizontal,
			bounds:      Rectangle{Width: 150, Height: 60},
			margins:     Margins{HNear: 20, VNear: 10, HFar: 4, VFar: 8},
			spacing:     15,
			alignment:   AlignHVDefault,
		},
		{
			name:        "container_alignment_applies_to_default_items",
			items:       []goldenSpec{gspec(40, 20, 40, 20, 0, 1, AlignHVDefault)},
			orientation: Vertical,
			bounds:      Rectangle{Width: 200, Height: 300},
			margins:     defaultMargins,
			spacing:     6,
			alignment:   AlignHFarVFar,
		},
	}
}

func runGoldenCase(c goldenCase) []LayoutResultItem {
	ctx := &LayoutContext{
		layoutItem2MinSizeEffective: make(map[LayoutItem]Size),
		dpi:                         96,
	}
	container := &goldenContainer{}
	container.ctx = ctx
	container.visible = true
	container.margins96dpi = c.margins
	container.spacing96dpi = c.spacing
	container.alignment = c.alignment

	items := make([]LayoutItem, 0, len(c.items))
	stretch := make(map[win.HWND]int)
	for i, s := range c.items {
		handle := win.HWND(i + 1)
		items = append(items, &goldenItem{
			LayoutItemBase: LayoutItemBase{
				ctx:    ctx,
				handle: handle,
				geometry: Geometry{
					Alignment: s.alignment,
					MinSize:   s.min,
					MaxSize:   s.max,
					IdealSize: s.ideal,
				},
				visible: true,
			},
			ideal: s.ideal,
			flags: s.flags,
		})
		stretch[handle] = s.stretch
	}

	return boxLayoutItems(container, items, c.orientation, c.alignment,
		c.bounds, c.margins, c.spacing, stretch)
}

// TestLayoutGolden writes xui's golden data; skipped without
// XUI_GOLDEN_OUT so ordinary walk test runs are unaffected.
func TestLayoutGolden(t *testing.T) {
	out := os.Getenv("XUI_GOLDEN_OUT")
	if out == "" {
		t.Skip("XUI_GOLDEN_OUT not set; this test only regenerates xui's golden data")
	}

	sha, err := exec.Command("git", "rev-parse", "--short", "HEAD").Output()
	if err != nil {
		sha = []byte("unknown")
	}

	var b strings.Builder
	b.WriteString("// GENERATED by walk's TestLayoutGolden (tools/layout_golden in xui,\n")
	b.WriteString("// injected into a walk checkout with go test -overlay — see the README\n")
	b.WriteString("// there) — do not edit. Regenerate with:\n")
	b.WriteString("//   go test -overlay <overlay.json> -run TestLayoutGolden\n")
	fmt.Fprintf(&b, "// walk commit: %s\n\n", strings.TrimSpace(string(sha)))
	b.WriteString("const WALK_GOLDEN: &[(&str, &[[i32; 4]])] = &[\n")

	for _, c := range goldenCases() {
		results := runGoldenCase(c)
		fmt.Fprintf(&b, "    (%q, &[\n", c.name)
		for _, r := range results {
			fmt.Fprintf(&b, "        [%d, %d, %d, %d],\n",
				r.Bounds.X, r.Bounds.Y, r.Bounds.Width, r.Bounds.Height)
		}
		b.WriteString("    ]),\n")
	}
	b.WriteString("];\n")

	if err := os.WriteFile(out, []byte(b.String()), 0o644); err != nil {
		t.Fatal(err)
	}
	t.Logf("wrote %s", out)
}
