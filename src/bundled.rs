//! Closed, trusted source list. Parsing headers never expands graph calls.
use crate::composite::Definition;
use std::sync::LazyLock;

pub(crate) struct Generator {
    pub definition: Definition,
    pub category: &'static str,
    pub source: &'static str,
}

pub(crate) static GENERATORS: LazyLock<Vec<Generator>> = LazyLock::new(|| {
    [
        (
            "generator/weathering",
            include_str!("../library/dirt.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/stains.matdesk"),
        ),
        (
            "generator/textile",
            include_str!("../library/fabric.matdesk"),
        ),
        (
            "generator/textile",
            include_str!("../library/twill.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/grunge.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/edge_wear.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/cavity_dirt.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/leaks.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/scratches.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/cracks.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/peeling.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/grime.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/smudges.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/spatter.matdesk"),
        ),
        (
            "generator/weathering",
            include_str!("../library/rust.matdesk"),
        ),
        ("generator/noise", include_str!("../library/ridges.matdesk")),
        ("generator/shape", include_str!("../library/studs.matdesk")),
        (
            "generator/placement",
            include_str!("../library/bricks.matdesk"),
        ),
    ]
    .into_iter()
    .map(|(category, source)| Generator {
        category,
        definition: Definition::inline(source).expect("invalid bundled graph"),
        source,
    })
    .collect()
});

pub(crate) fn resolve(name: &str) -> Option<&'static Definition> {
    GENERATORS
        .iter()
        .map(|g| &g.definition)
        .find(|d| d.name == name)
}
