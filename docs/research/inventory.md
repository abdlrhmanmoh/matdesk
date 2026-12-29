# Material Maker: what the files actually define

[Loader](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/loader.gd#L22) keys predefined generators by basename. [Construction](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/loader.gd#L251) can infer a class from contents before dispatch by type. [Shader generation](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/nodes/gen_shader.gd#L726) substitutes parameters and inputs in a UV/output/context-dependent expression, with declarations guarded by variants. [Type registry](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/io_types.mmt) contains conversions, e.g. float to replicated RGB. Thus one shader file need not be one render pass. Conversely one palette item can hide buffers, a feedback computation and a shader. Do not infer compute cost, API purity or even menu visibility from file count.

## Data contract

[nodes.jsonl](nodes.jsonl) is UTF-8, one compact JSON object per tracked addons/material_maker/nodes/*.mmg, sorted by stem. All 399 at the README pin: 340 shader and 7 material_export (both structural **primitive**, the latter sinks/templates), 52 graph (**composite**). Not the separate runtime class list, project examples, user libraries, menu aliases or expanded generic variants. No shader bodies copied. [Upstream MIT](MaterialMaker-MIT.md) included for metadata.

* id = basename, name = serialized internal name, label = graph label or shader model name, source = immutable file URL. parameters gives saved keys, not a schema or guaranteed exposed controls. Graph controls can be remote widgets linked to multiple children.
* inputs/outputs preserve array order from shader_model or gen_inputs/gen_outputs IOS ports. Zero-based index is authoritative. Selected metadata includes name, type, shortdesc, label, default, function and group_size where present. Defaults are raw, possibly shader strings. Missing key = unknown/not declared; [] = declared empty. 342 records have at least one unnamed output; no invented semantic identifiers. Types are raw tokens, not normalized Rust types. A function input may be queried at modified UVs.
* children maps local names to serialized type, edges are [from,from_port,to,to_port] as stored, 626 direct wires. instances counts direct child types; dependencies is their unique intersection with file stems; runtime is recognized non-library machinery (including inline shader/graph, not a link to another file). unknown is unmatched direct types, empty here. This is not a dependency closure: no GLSL calls/includes, implicit textures, remote links, bindings, aliases or loader migrations inferred. occlusion2 contains an inline graph (shader, buffer, two IOS and remote); its inner wires are excluded. Iterate-buffer wiring need not be a DAG.
* flags records structural issues. smooth_curvature2 required removing trailing commas outside strings before JSON parsing. credit_hint_lines are one-based source lines matching copyright, license, shadertoy, creativecommons or HTTP(S), 33 files; neither permission nor a comprehensive attribution scan.

Queries from this directory:

~~~sh
jq -r 'select(.kind=="composite" and (.runtime|index("iterate_buffer"))) | .id' nodes.jsonl
jq -r 'select(.dependencies|index("blend")) | [.id,.instances.blend] | @tsv' nodes.jsonl
jq -r 'select(any(.outputs[]?; .type=="sdf2d")) | .source' nodes.jsonl
jq 'select(.id=="slope_blur") | {inputs,outputs,children,edges}' nodes.jsonl
~~~

For a porting backlog, expand dependencies by id with a visited set, then manually inspect inline shaders and stateful runtime types. Start with [buffer](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/nodes/gen_buffer.gd), [iteration](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/nodes/gen_iterate_buffer.gd) and the [algorithm comparisons](algorithms.md). A linked scalar controlling both sampling stride and buffer size is an important dependency even when absent from wires.
