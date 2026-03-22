# Scene Viewer

A simple glTF/GLB scene viewer built with Bevy.

## Install

```bash
cargo install --path .
```

## Usage

```bash
scene_viewer /path/to/model.glb
scene_viewer model.gltf#Scene1  # select specific scene
```

### Options

- `--depth-prepass` — enable depth prepass
- `--occlusion-culling` — enable occlusion culling
- `--deferred` — enable deferred shading
- `--add-light` — spawn a light even if the scene has one
- `--convert-scene-coordinates` / `--convert-mesh-coordinates` — coordinate conversion

### Controls

- **WASD** — move camera
- **Mouse** — look around
- **L** — animate light direction
- **U** — toggle shadows
- **C** — cycle cameras

## Desktop Integration (Pop!_OS / COSMIC)

To add "Open With → Scene Viewer" for `.glb`/`.gltf` files:

```bash
cp scene_viewer.desktop ~/.local/share/applications/
update-desktop-database ~/.local/share/applications/
xdg-mime default scene_viewer.desktop model/gltf-binary
xdg-mime default scene_viewer.desktop model/gltf+json
```
