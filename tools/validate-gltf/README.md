# glTF checks

Independent validation of exported garments with the
[Khronos glTF validator](https://github.com/KhronosGroup/glTF-Validator)
(npm package `gltf-validator`, Apache-2.0). Exports must report 0 errors and
0 warnings; infos are allowed.

```bash
cargo run -p oxy-cli --release -- drape --sample=t-shirt --export /tmp/t-shirt.glb
(cd tools/validate-gltf && npm install && node validate.mjs /tmp/t-shirt.glb)
```

`node_modules/` and `package-lock.json` are not committed.
