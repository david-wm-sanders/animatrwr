# Add a typed Fluent locale

Inspect the source language, translation directory, build script and runtime catalogue registration together. Keep the simulation independent of the active language.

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

1. Include the locale in discovery or explicit registration as required by the host. Preserve variable names and selector semantics. Keep typed argument declarations attached to their source messages.
2. Regenerate the typed accessors through the host build. Look for `msg_playback_pause()` and `msg_playback_resume()` in the controls module. The keys returned by [button_key](../examples/control.rs) illustrate selection. Use the generated methods in presentation.
3. Keep the old language until the replacement loads. Refresh mounted labels and help together. Keep test catalogues out of release selection.

**First check.** Run [button_offers_next_action](testing.md#run-the-example). Then pause and switch languages in the host. Expect the expanded Resume label without resuming motion. If the key compiles but the text stays unchanged, check the selected bundle and refresh trigger. If it works only in the source directory, check packaging and embedding.
