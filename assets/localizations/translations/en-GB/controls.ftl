### Viewer controls, button labels and keyboard help.

## Selection

search-open-picker = Find a model, clip or package
# In LAB BENCH the picker searches animations only.
search-open-clip-picker = Find an animation
model-previous = Previous model
model-next = Next model
model-no-alternatives = Only one model available

## Playback

playback-previous-clip = Previous clip
playback-next-clip = Next clip
playback-step-back = Step back one frame
playback-step-forward = Step forward one frame
# The button keeps this title as its action changes between play, pause and replay.
playback-toggle = Toggle playback
playback-play = Play
playback-pause = Pause
playback-replay = Replay
playback-toggle-help = Pause, resume or replay
playback-loop-one-shots = Loop one-shot clips

## Camera — Shared

camera-heading = Camera
# The help panel pairs this input label with the wheel action for the current view.
camera-wheel-label = Wheel

## Camera — Single view
## Orbit moves the camera around the selected character.

camera-orbit-left = Orbit left
camera-orbit-right = Orbit right
camera-orbit-up = Orbit up
camera-orbit-down = Orbit down
camera-zoom-in = Zoom in
camera-zoom-out = Zoom out
camera-drag-orbit = Drag to orbit
camera-wheel-zoom = Zoom in / out
# Holding Shift speeds up keys and on-screen buttons only.
camera-boost-orbit-zoom = Triple orbit and zoom speed

## Camera — LAB BENCH
## The camera moves freely through the grid.

camera-strafe-left = Strafe left
camera-strafe-right = Strafe right
camera-move-forward = Move forward
camera-move-backward = Move backward
camera-move-up = Move up
camera-move-down = Move down
camera-mouse-look = Hold to look around
camera-capture-pointer = Capture pointer · M to release
camera-capture-help = Toggle pointer capture

# Holding Shift gives a temporary boost.
camera-move-faster = Move faster
# These buttons and the wheel change the movement speed setting.
camera-decrease-speed = Reduce movement speed
camera-increase-speed = Increase movement speed
camera-wheel-speed = Change movement speed

camera-snap-views = Front, side, top
# Hold Ctrl to snap to the opposite side.
camera-reverse-snap = Reverse snap

## Display

display-heading = Display
display-show-skeleton = Show skeleton
# Shows the character in its original bind pose.
display-bypass-skinning = Bypass skinning
display-toggle-colours = Switch between model and bone colours
display-model-colours = Model colours
display-bone-colours = Bone colours
display-vsync = Vertical sync
display-visibility-cycle = Cycle voxel diagnostics

## Bone rotation

rotation-cycle = Cycle bone rotation
rotation-title = Bone rotation
rotation-shortest-arc = Shortest arc
rotation-corrected-slerp = Corrected SLERP
# The lower and upper angles come without degree symbols.
# $low (String)
# $high (String)
rotation-local-transport = Local transport ({ $low }°–{ $high }°)

## Surface opacity
## Single-view preview. Closing the panel leaves the current effect in place.

opacity-title = Surface opacity
opacity-uniform = Uniform
opacity-sweep = Boots to hat
opacity-reveal = Reveal (%)
opacity-fade-in = Fade in
opacity-fade-out = Fade out
opacity-duration = Duration (s)
# Time spent accelerating and decelerating at each end.
opacity-easing = Easing (ms)
# Width is a multiple of character height. Padding is in local model units.
opacity-width = Band width (×)
opacity-padding = Padding (units)
opacity-reset = Off / reset

## Photography

photo-save = Save photograph
photo-ready = Ready
photo-saving = Photograph in progress

## Window and view

special-heading = Special
view-enter-grid = Enter LAB BENCH
view-exit-grid = Return to single view
window-fullscreen = Fullscreen
view-toggle-controls = Hide or restore controls

## Language

language-picker = Language
# Write the language name in its own language, as shown in the language picker.
language-name = English (UK)
language-system = System language
language-choice-hint = Choose a language or follow the system.
language-switch-failed = Could not load the language

## Viewer settings
## The saved value can differ from a temporary command-line choice.

settings-title = Settings
settings-interface = Interface
settings-panel-opacity = HUD panel opacity (%)
settings-help-seconds = Control help (s)
settings-notice-seconds = Notifications (s)
settings-statistics = Frame and voxel statistics
settings-reset-interface = Reset interface
settings-help-sample = This is how long control help stays visible.
settings-notice-sample = This is a sample notification.

## Playback settings

settings-playback = Playback
settings-playback-speed = Speed (%)
settings-transition-seconds = Cross-fade (s)
settings-looping = Loop one-shots on launch
settings-start-paused = Start paused
settings-playback-hint = Apply changes speed now and sets the next cross-fade. Zero seconds switches instantly. Looping and pause settings take effect next launch.
settings-reset-playback = Reset playback

## Appearance settings

settings-appearance = Appearance
settings-background = Background
settings-outlines = Outlines
settings-selection-glow = Selection glow
settings-glow-cyan = Cyan
settings-glow-dark = Dark contrast
settings-glow-minimum = Distant glow radius (px)
settings-glow-maximum = Close glow radius (px)
settings-reset-glow-range = Reset glow radii
settings-glow-hint = High and Ultra only. Marks the selected model in both views. Try dark contrast on light backgrounds.
settings-ink = Outline colour
settings-red = Red
settings-green = Green
settings-blue = Blue
settings-thickness = Thickness (%)
settings-minimum-width = Minimum (px)
settings-maximum-width = Maximum (px)
settings-standard-widths = Standard outlines · Pixel limits apply after scaling. Edges use quarter-pixel steps.
settings-reset-appearance = Reset appearance
settings-window-size = Window size
settings-graphics = Graphics
settings-graphics-auto = Auto
settings-graphics-low = Low
settings-graphics-medium = Medium
settings-graphics-high = High
settings-graphics-ultra = Ultra
settings-graphics-requested = Requested
settings-graphics-active = Active
settings-graphics-saved = Saved
settings-graphics-restart = Changes take effect on restart.
settings-graphics-wait = Waiting for a frame
settings-reset-display = Reset display
settings-orbit-speed = Orbit speed (%)
settings-zoom-speed = Key and button zoom (%)
settings-wheel-speed = Wheel zoom (%)
settings-drag-speed = Drag sensitivity (%)
settings-invert-drag = Invert vertical drag
settings-walk-speed = LAB BENCH walking speed (%)
settings-shift-speed = Shift multiplier (×)
settings-fade = Fade nearby characters
settings-hidden = Hidden (units)
settings-opaque = Fully opaque (units)
settings-inherited = Inherited
settings-pinned = Override
# $value (String)
settings-default = Default { $value }
settings-launch = Command line takes priority this session.
settings-reset = Reset
settings-reset-range = Reset distances
settings-reset-camera = Reset camera
settings-reset-all = Reset tabs
settings-apply = Apply
settings-cancel = Cancel
settings-retry = Retry
settings-saved = Preferences saved
settings-disabled = Preview only. Restart without --no-settings to save.
settings-blocked = Preview only. Check settings.toml and restart.
settings-changed = Settings changed on disk. Cancel and restart to reload.
settings-write-failed = Could not save. Check file permissions and retry.
settings-autosave-changed = Choices not saved. Settings changed on disk. Restart to reload.
settings-autosave-failed = Choices not saved. Check file permissions.
settings-invalid = Cannot edit safely. Check the sections in settings.toml.

## Keyboard help

help-keyboard-shortcuts = Keyboard shortcuts
help-tools-heading = Tools
help-selection-playback-heading = Selection and playback
# Used in help, tooltips and dialog buttons. The viewer supplies the key or key combination.
# $action (String)
# $key (String)
shortcut-label = { $action } ({ $key })
focus-move = Move focus
focus-activate = Activate focused button
dialog-escape-help = Close dialog or confirm quit
dialog-close = Close

## Shared button states

button-tap-or-hold = Tap or hold
button-pressed = Pressed
toggle-enabled = On
toggle-disabled = Off
button-single-view-only = Single view only
button-character-loading = Character loading

## Quit confirmation

quit-confirm-title = Confirm quit?
# Y is the only key that confirms quitting. Keep the binding visible.
quit-yes = [Y]es
quit-no = No

## Retained messages without direct callers

view-hide-controls = Hide controls
search-confirm-hint = Search, then confirm with Enter
tool-shortcut-hint = Select a tool or use its shortcut
