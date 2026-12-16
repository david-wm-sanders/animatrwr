# hollowrwr

Find enclosed voxels in an RWR character and export an optimised copy. The tool runs offline and needs only a UTF-8 model XML file. **Keep the original for editing.** Removed voxels can become visible if you change the model later.

## Build and run

Run from the workspace root. Replace `costume_panda.xml` with your source path. Choose a new filename in an existing directory for each export.

```powershell
cargo build --release --locked -p hollowrwr
$exe = './target/release/hollowrwr.exe'
& $exe costume_panda.xml --analyse
& $exe costume_panda.xml --output panda_optimised.xml
& $exe costume_panda.xml --method faces --output panda_faces.xml
```

On Linux and macOS the executable is `target/release/hollowrwr`. Use `--help` for the full argument list. To try the analyser without game files, run

```sh
cargo run --locked -p hollowrwr -- tools/hollowrwr/tests/fixtures/shift.xml --analyse
```

## Choose a filter

`--analyse` compares both methods without writing files. Percentages use **all XML voxels** as the denominator, including skipped records. The example fixture has 11 voxels. Eight are eligible. Faces can remove one and Neighbours keeps all 11.

| Export method | Required opaque neighbours on the same stick | Trade-off |
| --- | --- | --- |
| `neighbours` (default) | All 26 surrounding cells | Keeps diagonal cover at edges and corners. Start here. |
| `faces` | Six face-adjacent cells | Removes more material. Can change colours or expose gaps at oblique angles. |

Both methods use the original occupancy for every test. A neighbouring limb can move away during playback, so its voxels cannot cover a point on another stick. Unbound voxels, conflicting stick assignments and voxels with alpha other than one are kept and provide no cover. Repeated references to the same stick are unambiguous.

## Output guarantees and limits

- The destination must be new. The tool refuses the source, aliases and existing files. Errors go to stderr with a non-zero exit code.
- The tool removes selected definitions and references, renumbers the remaining references and preserves group order, including groups left empty. It reparses the temporary file, checks voxels and bindings and compares the complete skeleton byte for byte before publishing.
- Analysis accepts a wider range of metadata than export. Export supports standard model tables, optional model name and author, comments and plain notes. It rejects unrecognised elements, attributes and unexpected text that could carry stale references. This includes the free-text `//voxels` tail ranges in some vanilla models. Keep those originals intact.
- The source reader supports coordinates and stick counts beyond the animatrwr renderer's limits. A successful export does not establish compatibility with a particular renderer or game version.

Compare both files in separate scratch packages with [Photographrwr](../../README.md#export-an-animation-with-photographrwr). Match the clip, time and camera, including an oblique close-up of bent joints. Check the result in RWR before distribution. The current checks cover XML and Photographrwr. In-game loading remains unverified.
