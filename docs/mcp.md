# Working with an agent

`matdesk --mcp [FOLDER]` lets an AI agent make materials: it finds nodes, writes a graph, looks at the result and exports the maps. It speaks the [Model Context Protocol](https://modelcontextprotocol.io) over stdio, runs locally on the CPU and needs no network.

## Connect it

The quickest way is to let the agent do it, with the [setup file](agent-setup.md) that the README names. [By hand](connect.md) it takes two commands. To use your own build instead, run `cargo build --release` once.

Without a folder the server uses `matdesk-materials` in the home folder and makes it if it is missing. A folder that is named has to exist.

The agent's program starts the server itself. Most read a JSON file with this shape; use absolute paths:

```json
{
  "mcpServers": {
    "matdesk": {
      "command": "/path/to/matdesk/target/release/matdesk",
      "args": ["--mcp"]
    }
  }
}
```

Clients that add servers from a terminal take the same command after their own `mcp add matdesk --`. After an update, restart the agent.

## Tools

|Tool|What the agent does with it|
|---|---|
|`find_nodes`|Without a query: the [language guide](../src/mcp/guide.md), complete materials to start from and every node and ready graph with its arguments. With names: meaning, limits and examples, or the whole text of a complete material. With words: a search.|
|`write_graph`|Saves a new graph, or replaces exact pieces of an existing one. A graph with an error is not saved. Adds the model, drawing or helper graph that a ready material reads, unless the folder has one. Answers with the range of every step that changed and [likely mistakes](inspect.md#every-step-at-once).|
|`look`|A picture of the material, of a [model file](models.md) with its slots and UV problems, of a graph on its model, of one step or of all steps, zoomed in if asked, beside a reference PNG or JPEG if there is one, or up to nine versions over one or two parameters. `view=final` is the [finished picture](final.md), with light that bounces. Gives figures too: colors, roughness and contrast at three sizes, for the reference as well, and how far a tile will [show its repetition](#repetition). A PNG or JPEG photo in the folder is shown with its main colors. Also lists the folder and returns the text of a graph.|
|`export_maps`|Writes the maps, `material.json` and a copy of the graph with every file it needs into a new numbered directory under `exports`. Normals and height have 16 bits and the rest 8, unless the graph or the call [says otherwise](pbr.md#bit-depth). Also saves single steps such as a mask, and with `target` the [files of one engine](pbr.md#files-for-an-engine) or, with `target=final`, the [finished picture](final.md) in full size instead of maps. `models` runs a [graph for models](models.md#one-graph-many-models) on each of a list.|

The lists come from the program itself, so new nodes appear without any change here.

## Repetition

A tile that looks good alone can still give itself away on a wall, because the eye finds the same broad patch in every repeat. `look` gives a figure for that: the spread of the color, in CIELAB, that sits in one to three waves over the tile, and the place where it is strongest. Next to repeated pictures of the ready materials, below 3 it was seldom seen and above 5 easily. A planned pattern, such as a window or a blanket, has a high figure too, and that is no fault. A single odd board or stone barely moves the figure, so `view=tiled` is still the last word.

![Snowy cobbles, mossy brick, a tin roof and painted steel, repeated three times each way; below each its wide version](images/repetition.jpg)

Above, `snowy_cobbles`, `mossy_brick`, `tin_roof` and `painted_steel`, three tiles each way. Below, `snowy_street`, `mossy_wall`, `rusty_roof` and `steel_plate`, also three tiles each way. A tile of these is larger, so the picture shows more meters, and its patches are many and small instead of few and broad.

|Closer|Figure|Wide|Figure|
|---|---|---|---|
|`painted_steel`, `weathered_steel`|17.1, 11.2|`steel_plate`|3.2|
|`snowy_cobbles`|8.3|`snowy_street`|1.6|
|`wet_asphalt`|6.8|`rainy_road`|1.9|
|`wet_cobbles`|6.5|`rainy_street`|3.2|
|`tin_roof`|6.4|`rusty_roof`|1.4|
|`mossy_brick`|6.1|`mossy_wall`|2.6|
|`dusty_tiles`|4.2|`dusty_floor`|1.6|
|`oak_floor`|1.3, with one pale board|`oak_boards`|0.8|

## What it may touch

- Everything stays inside the folder. Absolute paths, `..`, hidden files and links that lead out are refused, also inside imports. The answer does not reveal whether a file outside exists.
- It writes `.matdesk` files and new export directories, nothing else. It never deletes and never changes an earlier export. A number is not used again while a higher one exists.
- Replacing a whole graph that exists needs `replace: true`. Graphs are read again for every call, so you can edit them by hand at any time.
- It has no other access to the computer. The agent's own program may.

## Limits

Pictures are 128 to 1024 pixels and are reduced a little when the file would exceed 700 KB, since common clients refuse results above 1 MB. Maps go up to 8192 pixels, which needs several gigabytes of memory. Graph files are at most 1 MiB and messages 4 MiB. Calls run one after another; `--threads N` limits the cores. Results of the last looks stay in memory, at most 512 MB, so a look from another side or after a small change is quicker than the first. A large export can take longer than some clients wait. It goes on, the files are in the folder, and the next answer names them. References are PNG or JPEG files without transparency.

## Protocol

The server answers the revision without a handshake (2026-07-28) and those that open with `initialize` (2024-11-05 to 2025-11-25). It offers tools only. Mistakes in a graph or an argument come back as tool results with `isError`, so that the agent reads and fixes them.
