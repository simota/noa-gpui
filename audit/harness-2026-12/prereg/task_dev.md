Bug report for noa-gpui-core (two related problems in accessibility and AnchorNav):

1. A widget made of accessibility items (one item per entry, each with its own tooltip, such as AnchorNav) is described to assistive technology by the tooltip of whatever item sits at the widget's center. For an AnchorNav whose middle anchor has a cut-short title, the navigation landmark's description becomes that one anchor's full title. A widget that exposes accessibility items should not get the center tooltip as its own description; its items keep their own.
2. In a narrow AnchorNav, a heading (added with `.heading(...)`) longer than the nav is drawn past the nav's right edge. Headings must stay inside the nav, as the anchor titles do.
