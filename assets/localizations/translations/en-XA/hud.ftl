loading-character = [Ļöåðïñĝ ţĥé çĥåŕåçţéŕ…]
grid-models = { $count ->
    [one] [LÅB· BÉNCH· ({ $count } mödél·)]
   *[other] [LÅB· BÉNCH· ({ $count } mödéls··)]
    }
saved = [Scréénshöt·· såvéd·]
photo-failed = [Phötögråph··· fåïléd··]
photo-camera = [Nö· vïéwér·· çåmérå··]
photo-viewport = [Nö· vïsïblé·· vïéwpört··]
photo-character = [Çhåråçtér··· ïs· nöt· réådy·]
photo-model = [Nö· séléçtéd·· mödél·]
photo-pixels = [Mïssïng·· sçréénshöt··· pïxéls··]
spawn-failed = [Spåwn· fåïléd··: { $reason }]
switch-failed = [Swïtch·· fåïléd··: { $reason }]
waiting = [Wåïtïng·· för· stårtûp·· cåtålögûé···]
scanning = [Scånnïng·· { $package }]
loading = [Löådïng·· { $package }]
files = [Löådïng·· { $package }   |   { $ready }/{ $total } fïlés·]
cancel-hint = [{ $shortcut } tö cåncél··]
benchmark = [Bénchmårk···: { $preset }]
quick = [Qûïçk·]
standard = [Ståndård··]
catalogue = [Löådïng·· cåtålögûé···...]
single-warmup = [Sïnglé·· wårmûp··]
playing-warmup = [Plåyïng·· wårmûp··]
paused-warmup = [Påûséd·· wårmûp··]
playing = [Plåyïng··]
paused = [Påûséd··]
transitions = [Grïd· trånsïtïöns···]
discovery-failed = [Påçķåĝé ðïšçövéŕý fåïļéð: { $reason }]
metrics = [FPS: { $fps } ({ $ms } ms) ··]
full-count = [Vöxëls: { $gpu } gpu ··]
filtered-count = [Vöxëls: { $gpu } gpu / { $source } src ({ $percent }%) ··]
package-label = [Päçkåġë··]:
animations-label = [Äñïmåţïönš···]:
model-label = [Möðël··]:
clip-label = [Çlïp··]:
indexed-name = [{ $position }] { $name }
embedded = [· Embedded character ··]
skipped = { $total ->
    [one] Škïppëd·· { $total } model
   *[other] Škïppëd·· { $total } models
    } · { $incompatible } incompatible, { $failed } invalid or empty, { $wrong } wröng· týpë··
