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
        (
            "generator/weathering",
            include_str!("../library/rust_bloom.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/tiles.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/planks.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/herringbone.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/chevron.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/basket_weave.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/hexagons.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/setts.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/shingles.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/piece_relief.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/courses.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/piece_face.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/wood_grain.matdesk"),
        ),
        ("generator/surface", include_str!("../library/hide.matdesk")),
        (
            "generator/surface",
            include_str!("../library/chippings.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/split_wood.matdesk"),
        ),
        (
            "generator/textile",
            include_str!("../library/denim_weave.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/aggregate.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/gravel.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/leather.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/plaster.matdesk"),
        ),
        (
            "generator/textile",
            include_str!("../library/cloth.matdesk"),
        ),
        ("generator/textile", include_str!("../library/knit.matdesk")),
        (
            "generator/metal",
            include_str!("../library/perforated.matdesk"),
        ),
        (
            "generator/metal",
            include_str!("../library/tread_plate.matdesk"),
        ),
        (
            "generator/metal",
            include_str!("../library/corrugated.matdesk"),
        ),
        (
            "generator/metal",
            include_str!("../library/wire_mesh.matdesk"),
        ),
        (
            "generator/surface",
            include_str!("../library/flush_stones.matdesk"),
        ),
        ("generator/water", include_str!("../library/water.matdesk")),
        (
            "generator/water",
            include_str!("../library/water_level.matdesk"),
        ),
        ("generator/noise", include_str!("../library/ridges.matdesk")),
        ("generator/shape", include_str!("../library/studs.matdesk")),
        (
            "generator/placement",
            include_str!("../library/bricks.matdesk"),
        ),
        (
            "generator/placement",
            include_str!("../library/pattern_grid.matdesk"),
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
