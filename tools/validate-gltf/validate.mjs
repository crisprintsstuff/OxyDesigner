// Validate .glb files with the Khronos glTF validator.
// Usage: node validate.mjs file.glb [...]. Exits 1 if any file has errors or warnings.
import validator from 'gltf-validator';
import { readFileSync } from 'fs';

let bad = false;
for (const f of process.argv.slice(2)) {
  const r = await validator.validateBytes(new Uint8Array(readFileSync(f)), { maxIssues: 50 });
  const i = r.issues;
  console.log(
    `${f.split('/').pop()}: errors ${i.numErrors}, warnings ${i.numWarnings}, infos ${i.numInfos}; ` +
      `meshes ${r.info.meshCount ?? '-'}, materials ${r.info.materialCount ?? '-'}, ` +
      `vertices ${r.info.totalVertexCount ?? '-'}, triangles ${r.info.totalTriangleCount ?? '-'}`,
  );
  for (const m of i.messages.filter((m) => m.severity <= 2).slice(0, 12)) {
    console.log(`   [${m.severity}] ${m.code} ${m.pointer ?? ''} ${m.message}`);
  }
  if (i.numErrors > 0 || i.numWarnings > 0) bad = true;
}
process.exit(bad ? 1 : 0);
