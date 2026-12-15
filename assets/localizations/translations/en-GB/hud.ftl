loading-character = Loading character…
# $count (Number)
grid-models = { $count ->
    [one] LAB BENCH ({ $count } model)
   *[other] LAB BENCH ({ $count } models)
    }
saved = Screenshot saved
photo-failed = Photograph failed
photo-camera = No viewer camera
photo-viewport = No visible viewport
photo-character = Character is not ready
photo-model = No selected model
photo-pixels = Missing screenshot pixels
# $reason (String)
spawn-failed = Spawn failed: { $reason }
# $reason (String)
switch-failed = Switch failed: { $reason }
waiting = Waiting for startup catalogue
# $package (String)
scanning = Scanning { $package }
# $package (String)
loading = Loading { $package }
# $package (String)
# $ready (Number)
# $total (Number)
files = Loading { $package }   |   { $ready }/{ $total } files
# $shortcut (String)
cancel-hint = { $shortcut } to cancel
# $preset (String)
benchmark = Benchmark: { $preset }
quick = Quick
standard = Standard
catalogue = Loading catalogue...
single-warmup = Single warmup
playing-warmup = Playing warmup
paused-warmup = Paused warmup
playing = Playing
paused = Paused
transitions = Grid transitions
# $reason (String)
discovery-failed = Package discovery failed: { $reason }
# $fps (String)
# $ms (String)
metrics = FPS: { $fps } ({ $ms } ms)
# $gpu (String)
full-count = Voxels: { $gpu } gpu
# $gpu (String)
# $source (String)
# $percent (String)
filtered-count = Voxels: { $gpu } gpu / { $source } src ({ $percent }%)
package-label = Package:
animations-label = Animations:
model-label = Model:
clip-label = Clip:
# $position (String)
# $name (String)
indexed-name = [{ $position }] { $name }
embedded = Embedded character
# $total (Number)
# $incompatible (String)
# $failed (String)
# $wrong (String)
skipped = { $total ->
    [one] Skipped { $total } model
   *[other] Skipped { $total } models
    } · { $incompatible } incompatible, { $failed } invalid or empty, { $wrong } wrong type
