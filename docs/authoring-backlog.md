# Authoring backlog

**Historical proposals.** S1–S4, C1–C4, P1–P3 and N1 are now covered by the [authoring guide](authoring.md). See the [roadmap](roadmap.md), [decisions](decisions.md) and [visual checks](visual-regression.md) for current behavior. The original problems and sketches below document the experience of building the [first brick wall](../examples/brick_wall/wall.matdesk); they are not the current API.

## Rules for every item

- Keep [version 1](subgraphs.md#file-version) results identical. Add operations or optional arguments; do not change `noise`, `fbm`, `warp`, `normal` or existing defaults.
- Keep periodic edges on both axes, deterministic seeds and results independent of worker count. Test 512² and 2048², plus a non-square domain.
- Follow the descriptor, `Node::parameters`, `visit_inputs!`, `Node::kind` and `src/operation.rs` notes in [AGENTS.md](../AGENTS.md). Update `tests/discovery.rs` and the entry counts.

## Placement

The brick wall graph spends about 25 lines on coordinates before any material work: see `y` through `ov` in [wall.matdesk](../examples/brick_wall/wall.matdesk).

### P1. Course layout with per-piece data

- **Problem:** `grid_layout` places stamps in equal cells. It cannot alternate long and short courses, and it does not expose a piece's ID, local coordinates or edge distance to ordinary fields.
- **Proposal:** a masonry or tile layout, e.g. `bricks(columns,rows,...)`, with alternating counts per course, stagger, joint slip and joint width. Outputs: signed edge distance, local X/Y, piece center and ID.
- **Open question:** native calls return one value. Decide between several calls over a shared layout value, or a bundled graph with several outputs built on P2 and P3.
- **Done when:** the brick wall layout reduces to a few lines, wraps with even course counts and keeps its layout when the resolution changes.

### P2. Random value per piece

- **Problem:** `region_random` needs a rasterized mask and `flood_fill`, and joints that close at low resolution merge pieces. `cells` returns edge distance but no ID.
- **Workaround today:** sample low-frequency `noise` at each piece center, once per value. The wall does this six times.
- **Proposal:** a hash of integer-valued fields, e.g. `random(x,y,seed)`, constant across a piece.
- **Done when:** the six noise lookups can be replaced, and tests cover seeds, wrapped indices and resolution changes.

### P3. Sample a field at a position

- **Problem:** absolute lookups are written as `field | warp(target_u-u,target_v-v,1)`, with `u` and `v` from `pixel_processor`. It is correct but obscure.
- **Proposal:** `sample(input,x,y)` in tile UV with wrapping and the usual `resample` choices, for gray and color. Consider plain `u()` and `v()` coordinate fields.
- **Done when:** it matches the `warp` form for gray, and color works. `warp` accepts gray only, so color currently needs channel splitting.

## Noise

### N1. Noise without visible lattice direction

- **Problem:** `noise` and `fbm` interpolate values on an axis-aligned lattice. Fine mortar grain showed horizontal and vertical streaks, more so after `normal`.
- **Workaround today:** bend the lookup with another noise and shear it by whole tiles, e.g. `warp(v,0-u,1)`. See `crumb`, `sand` and `clod` in the wall.
- **Proposal:** a separate periodic gradient noise with octaves. Free rotation breaks tiling, so offer only periodic orientations.
- **Done when:** a comparison graph shows both through `normal`, with seam tests on non-square domains.

## CLI and iteration

### C1. Set graph parameters from the command line

- **Problem:** trying `dirt=0` means editing or copying the file.
- **Proposal:** repeatable `--set NAME=VALUE` for root numeric parameters, for single nodes, `--pbr` and `--view`. Reject unknown names and nonnumeric values through the existing [error report](decisions.md#errors-and-cli).

### C2. Compare with a reference image

- **Problem:** side-by-side checks against a photo guided most corrections, but needed a throwaway graph with two [bitmap inputs](raster.md).
- **Proposal:** `--compare REFERENCE.png` writing a labeled pair at matching scale, with an optional crop window. The reference is a viewing aid only and never enters the material graph.

### C3. Re-render on save

- **Problem:** every CLI call starts cold, although a `Session` already reuses unchanged fields.
- **Proposal:** `--watch` around one session, keeping the last good output when an edit fails. This changes the one-command-per-invocation contract, so record it in [decisions](decisions.md) first.

### C4. Non-square materials

- **Problem:** `normal` assumes a square UV tile. A 3:2 wall needed its X slope corrected through `normal_encode` and `normal_decode`. `--view` takes one SIZE and evaluates square maps only.
- **Proposal:** an optional physical aspect on `normal`, defaulting to 1, and width and height for `--view`. Check whether `ao` and `curvature` need the same treatment.

## Syntax

### S1. Missing arithmetic

- `/` is rejected; use `divide(a,b)`. Add it at the precedence of `*` in `src/lang.rs`.
- `-field` is rejected; use `0-field`. Negative number literals already work.
- `min` and `max` take two inputs, so longer lists need nesting. Consider accepting more, lowered to the existing pairs.

### S2. Help output

- `--help` prints `matdesk: usage: ...` as one long line and exits with status 1. It should print a readable multiline summary to stdout and exit 0. Keep the failure status for real usage errors.

### S3. sRGB colors

- `rgb` takes linear components only, which makes picked photo colors hard to enter. Consider `srgb(180,105,75)`. A bare `#` starts a comment, so hex would need quoting.

### S4. Local reuse

- Repeated expressions need a separate imported graph file. Consider small graph definitions inside a file, using the existing typed sockets rather than a new function system.

## Keep

These worked well and should not regress: rendering any intermediate field, located errors, wrapping without extra setup, and fast full bakes. One local release run of the square wall with `--pbr 2048 2048` took 3.6 s. That is a single observation, not a benchmark.
