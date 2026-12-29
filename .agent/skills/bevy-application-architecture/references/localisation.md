# Add a typed Fluent locale

## Trace the build

1. The [host manifest](../examples/foundation/Cargo.toml) points `package.metadata.localization.catalog` at [localization.toml](../examples/foundation/assets/localizations/localization.toml). Its translation directory is relative to that file. The source and fallback are British English.
2. The optional desktop feature enables `bevy_fluent_typed` twice. The runtime uses `codegen`. The build dependency disables defaults and selects only `build`. [build.rs](../examples/foundation/build.rs) calls the generator for desktop builds.
3. [language.rs](../examples/foundation/src/language.rs) uses `translations!` to expose `Locale` and `Controls`, requests the controls scope and registers `texts::embed_manifest!()`. Rebuild after editing FTL. Leave generated files in Cargo's output directory.

Example source in `translations/en-GB/controls.ftl`, relative to the catalogue directory

```ftl
## Playback

playback-pause = Pause
playback-resume = Resume
```

Mirror the module for an expanded development locale in `translations/en-XA/controls.ftl`.

```ftl
## Playback

playback-pause = [ Pause rotation ]
playback-resume = [ Resume rotation ]
```

See the [English source](../examples/foundation/assets/localizations/translations/en-GB/controls.ftl) for both argument types. Put `# $shortcut (String)` directly above its message. Pass the translated key name to `msg_playback_pause_help`. The `# $count (Number)` declaration lets `msg_playback_cubes` select a plural from a number. Preserve variable names in [expanded English](../examples/foundation/assets/localizations/translations/en-XA/controls.ftl). Each language can supply its own plural categories and must keep a default branch.

## Switch a mounted control

Startup tries system preferences in order, normalises underscores and accepts exact release tags ignoring case. Unknown tags fall back to `en-GB`. Settings allows an immediate session choice independent of the speed draft. Only debug builds and tests offer `en-XA`. Its data can still be embedded in a release build.

`Switch::request` asks for the new locale and blocks duplicate requests while it loads. Keep reading the published `Controls` resource. On failure, show the error in the old language and allow another choice. On success [presentation](../examples/foundation/src/ui.rs) reads `Playback::paused()` and calls `msg_playback_resume()` or `msg_playback_pause()` on the new resource. Neither the button entity nor the action binding changes.

## Add a release locale

Copy the source module into a sibling language directory such as `translations/fr-FR/`. Translate its values, then rebuild. Add the generated locale's native name to `caption` so it is recognisable before switching. Extend the release choices test and exercise system selection, explicit switching and the relevant plural cases. Only the pseudo-locale is filtered from release choices.

**First check.** From the [example workspace](../examples/foundation/README.md), run `cargo test --locked --features desktop --bin pause_host live_translation_preserves_the_paused_widget`. This [schedule test](../examples/foundation/src/tests.rs) switches the embedded catalogue and checks the mounted caption, badge, accessible name and speed draft. Then pause and switch languages in the window. Expect the expanded Resume label without resuming motion. If a key compiles but the text stays unchanged, check the selected bundle and refresh trigger. If it works only in the source directory, check packaging and embedding.
