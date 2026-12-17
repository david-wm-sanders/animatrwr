### Character details, performance figures, progress and notifications.

## Character and selection

character-loading = [Ļöåðïñĝ ţĥé çĥåŕåçţéŕ…]
character-spawn-failed = [Spåwn· fåïléd··: { $reason }]
# The built-in character appears when no installed catalogue is available.
character-embedded = [· Embedded character ··]
package-label = [Päçkåġë··]:
animation-library-label = [Äñïmåţïönš···]:
model-label = [Möðël··]:
clip-label = [Çlïp··]:
# The viewer supplies the position and total together, for example 5/12.
selection-indexed-name = [{ $position }] { $name }

## Performance — Bottom left

# Both values are formatted numbers. Frame time is in milliseconds.
performance-frame-stats = [FPS: { $fps } ({ $ms } ms) ··]
# The viewer has already formatted the voxel total with digit separators.
voxel-count = [Vöxëls: { $count } gpu ··]

## Package switching

package-waiting-for-catalogue = [Wåïtïng·· för· stårtûp·· cåtålögûé···]
package-scanning = [Scånnïng·· { $package }]
package-loading = [Löådïng·· { $package }]
package-loading-progress = [Löådïng·· { $package }   |   { $ready }/{ $total } fïlés·]
package-cancel-hint = [{ $shortcut } tö cåncél··]
package-discovery-failed = [Påçķåĝé ðïšçövéŕý fåïļéð: { $reason }]
package-switch-failed = [Swïtch·· fåïléd··: { $reason }]
# Use the total for the plural. The three counts that follow are already formatted.
package-skipped-models = { $total ->
    [one] Škïppëd·· { $total } model
   *[other] Škïppëd·· { $total } models
    } · { $incompatible } incompatible, { $failed } invalid or empty, { $wrong } wröng· týpë··

## LAB BENCH — Model total

# Counts every spawned character in the grid, including off-screen characters.
grid-model-count = { $count ->
    [one] [LÅB· BÉNCH· ({ $count } mödél·)]
   *[other] [LÅB· BÉNCH· ({ $count } mödéls··)]
    }

## Benchmark — Presets

benchmark-title = [Bénchmårk···: { $preset }]
benchmark-preset-quick = [Qûïçk·]
benchmark-preset-standard = [Ståndård··]

## Benchmark — Phases

benchmark-phase-catalogue = [Löådïng·· cåtålögûé···...]
benchmark-phase-single-warmup = [Sïnglé·· wårmûp··]
benchmark-phase-playing-warmup = [Plåyïng·· wårmûp··]
benchmark-phase-playing = [Plåyïng··]
benchmark-phase-paused-warmup = [Påûséd·· wårmûp··]
benchmark-phase-paused = [Påûséd··]
benchmark-phase-grid-transitions = [Grïd· trånsïtïöns···]

## Photograph results

# The notification shows the file path separately.
photo-saved = [Scréénshöt·· såvéd·]
photo-failed = [Phötögråph··· fåïléd··]
photo-missing-camera = [Nö· vïéwér·· çåmérå··]
photo-missing-viewport = [Nö· vïsïblé·· vïéwpört··]
photo-character-not-ready = [Çhåråçtér··· ïs· nöt· réådy·]
photo-missing-model = [Nö· séléçtéd·· mödél·]
photo-missing-pixels = [Mïssïng·· sçréénshöt··· pïxéls··]
