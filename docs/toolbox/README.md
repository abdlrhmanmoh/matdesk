# The toolbox scene

The two texts behind [the picture in the README](../../README.md#a-whole-scene), as the agent left them.

- `scene.sculta` is the script of the models. Sculta (commit 36d0cfe) turned it into `scene.glb`, 62,546 triangles in eight material slots. That file, 4 MB, is not kept here.
- `scene.matdesk` is the graph of the materials. It reads `scene.glb` and [`barn_wood.matdesk`](../../examples/barn_wood.matdesk) from its own folder.

The maps and the picture:

```sh
matdesk scene.matdesk --pbr 4096 4096 maps
matdesk scene.matdesk --final 2560 1707 toolbox.png maps=maps samples=128 \
  yaw=31.62 pitch=13.97 lens=56.5 target=0.012,0.078,0.06 distance=0.920 fstop=9 focus=0.820 \
  backdrop=off sky=overcast sky_strength=.32 \
  lamp=yaw:88.00,pitch:42.00,size:0.18,distance:1.000,strength:2.100,kelvin:4300 \
  lamp=yaw:-45.00,pitch:30.00,size:0.8,distance:2.500,strength:0.550,kelvin:8000
```

On four cores at 2.3 GHz the maps took about 18 minutes and the picture about 7.
