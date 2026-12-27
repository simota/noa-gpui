use noa_gpui_layout::style::*;
use noa_gpui_layout::{LayoutTree, Style};
use noa_gpui_scene::Size as Viewport;

#[test]
fn stretched_wrapping_items_depend_on_their_contents() {
    let mut tree: LayoutTree<u32> = LayoutTree::new();
    let root = tree.add(
        Style {
            size: Size {
                width: length(100.0),
                height: length(100.0),
            },
            flex_wrap: FlexWrap::Wrap,
            ..Default::default()
        },
        None,
    );
    let item_style = Style {
        size: Size {
            width: length(60.0),
            height: auto(),
        },
        flex_shrink: 0.0,
        ..Default::default()
    };
    let first = tree.add(item_style.clone(), None);
    let second = tree.add(item_style, None);
    let content = tree.add(Style::default(), Some(0));
    let other_content = tree.add(Style::default(), Some(1));
    tree.set_children(root, &[first, second]);
    tree.set_children(first, &[content]);
    tree.set_children(second, &[other_content]);
    let viewport = Viewport::new(100.0, 100.0);
    tree.compute(root, viewport, |_, _| Viewport::new(10.0, 10.0));
    let before = tree.layout(first).rect.height;
    let sibling_before = tree.layout(second).rect;

    tree.mark_dirty(content);
    tree.compute(root, viewport, |key, _| {
        Viewport::new(10.0, if *key == 0 { 30.0 } else { 10.0 })
    });
    assert_ne!(tree.layout(first).rect.height, before);
    assert_ne!(tree.layout(second).rect, sibling_before);
    assert!(
        !tree.is_boundary(first),
        "a content change redistributes space between wrapped lines"
    );
}

/// A chain of nodes from the root down, ending in a measured leaf, laid out with the leaf
/// `before` and then `after`; the last node of the chain and its size each time.
fn grow_leaf(
    chain: &[Style],
    before: Viewport,
    after: Viewport,
) -> (LayoutTree<u32>, noa_gpui_layout::LayoutId, [Viewport; 2]) {
    let mut tree: LayoutTree<u32> = LayoutTree::new();
    let nodes: Vec<_> = chain
        .iter()
        .map(|style| tree.add(style.clone(), None))
        .collect();
    let leaf = tree.add(Style::default(), Some(0));
    for pair in nodes.windows(2) {
        tree.set_children(pair[0], &[pair[1]]);
    }
    let last = *nodes.last().unwrap();
    tree.set_children(last, &[leaf]);
    let sizes = [before, after].map(|size| {
        tree.mark_dirty(leaf);
        tree.compute(nodes[0], Viewport::new(200.0, 200.0), |_, _| size);
        let rect = tree.layout(last).rect;
        Viewport::new(rect.width, rect.height)
    });
    (tree, last, sizes)
}

fn window() -> Style {
    Style {
        size: Size {
            width: length(200.0),
            height: length(200.0),
        },
        ..Default::default()
    }
}

#[test]
fn boxes_stretched_in_a_floating_box_depend_on_their_contents() {
    let floating = Style {
        position: Position::Absolute,
        ..Default::default()
    };
    let stretched = Style {
        size: Size {
            width: length(60.0),
            height: auto(),
        },
        flex_shrink: 0.0,
        ..Default::default()
    };
    let (tree, node, [before, after]) = grow_leaf(
        &[window(), floating, stretched],
        Viewport::new(10.0, 10.0),
        Viewport::new(10.0, 30.0),
    );
    assert_ne!(before, after, "the floating box is as tall as its content");
    assert!(!tree.is_boundary(node));
}

#[test]
fn a_flex_basis_is_raised_by_the_contents_of_an_item_that_does_not_flex() {
    let item = Style {
        flex_basis: length(20.0),
        flex_shrink: 0.0,
        ..window()
    };
    let (tree, node, [before, after]) = grow_leaf(
        &[window(), item],
        Viewport::new(10.0, 10.0),
        Viewport::new(50.0, 10.0),
    );
    assert_ne!(before, after);
    assert!(!tree.is_boundary(node));
}

#[test]
fn a_boundary_sized_by_its_content_box_keeps_its_size_when_laid_out_alone() {
    let padded = Style {
        box_sizing: BoxSizing::ContentBox,
        padding: Rect::length(10.0),
        flex_shrink: 0.0,
        size: Size {
            width: length(50.0),
            height: length(50.0),
        },
        justify_content: JustifyContent::END,
        ..Default::default()
    };
    let leaf = Viewport::new(10.0, 10.0);
    let (mut tree, node, [_, size]) = grow_leaf(&[window(), padded], leaf, leaf);
    assert_eq!(size, Viewport::new(70.0, 70.0));
    assert!(tree.is_boundary(node));
    tree.compute_subtree(node, size, |_, _| leaf);
    assert_eq!(tree.layout(node).rect.width, 70.0);
}

#[test]
fn a_share_of_a_grid_track_as_large_as_its_content_depends_on_the_content() {
    let grid = |column: GridTemplateComponent<String>, row: GridTemplateComponent<String>| Style {
        display: Display::Grid,
        flex_shrink: 0.0,
        grid_template_columns: vec![column.clone(), column],
        grid_template_rows: vec![row],
        ..window()
    };
    let cell = Style {
        size: Size {
            width: percent(1.0),
            height: percent(1.0),
        },
        ..Default::default()
    };
    let content = || GridTemplateComponent::Single(auto());
    let share = || GridTemplateComponent::Single(minmax(length(0.0), fr(1.0)));
    for (columns, rows) in [
        (content(), share()),
        (share(), content()),
        (share(), share()),
    ] {
        let (tree, node, [before, after]) = grow_leaf(
            &[window(), grid(columns, rows), cell.clone()],
            Viewport::new(10.0, 10.0),
            Viewport::new(500.0, 500.0),
        );
        assert_eq!(tree.is_boundary(node), before == after);
    }
}

#[test]
fn an_absolute_box_limited_to_a_share_of_its_parents_height_follows_it() {
    let share = |min: bool| {
        let mut style = Style {
            position: Position::Absolute,
            // Just below the parent, where the room for it is the same at any height.
            inset: Rect {
                top: percent(1.0),
                ..Rect::auto()
            },
            ..Default::default()
        };
        let limit = if min {
            &mut style.min_size
        } else {
            &mut style.max_size
        };
        limit.height = percent(0.1);
        style
    };
    for (min, content) in [(false, 50.0), (true, 5.0)] {
        let mut tree: LayoutTree<u32> = LayoutTree::new();
        let root = tree.add(
            Style {
                size: Size {
                    width: auto(),
                    height: percent(1.0),
                },
                ..Default::default()
            },
            None,
        );
        let limited = tree.add(share(min), None);
        let leaf = tree.add(Style::default(), Some(0));
        tree.set_children(limited, &[leaf]);
        tree.set_children(root, &[limited]);
        for height in [200.0, 300.0, 120.0] {
            tree.compute(root, Viewport::new(200.0, height), |_, _| {
                Viewport::new(40.0, content)
            });
            assert_eq!(
                tree.layout(limited).rect.height,
                height * 0.1,
                "min: {min}, in {height}"
            );
        }
    }
}
