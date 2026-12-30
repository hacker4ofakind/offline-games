# Monopoly's sounds

These play next to the [shared ones](../../../../crates/arcade/assets/sounds/README.md), and work the same way.

| File name  | When it plays                                                                  | Suggested length |
|------------|--------------------------------------------------------------------------------|------------------|
| `move`     | A short tick for each space a piece hops (anyone's piece)                      | 0.05 - 0.1 s     |
| `card`     | A Chance or Community Chest card flipping over                                 | 0.3 - 0.6 s      |
| `build`    | A house or hotel going up                                                      | 0.2 - 0.5 s      |
| `cash_in`  | You receive money (passing GO, rent, a card) and anyone's Free Parking jackpot | 0.3 - 0.8 s      |
| `jail`     | Anyone is sent to jail                                                         | 0.5 - 1.2 s      |
| `bankrupt` | Any player goes bankrupt                                                       | 1 - 2 s          |
| `deal`     | A trade goes through, or someone wins an auction                               | 0.4 - 1.0 s      |

`move` plays once per hop, so a long move plays it ten or twenty times in a row: keep it very short and soft. On
Instant bot speed, bots make no dice, move, card or build sounds at all.
