# Sound effects

Drop sound files here, named exactly as below (`.wav`, `.mp3`, `.ogg` or `.flac`),
then rebuild with `cargo build --release`. They are embedded into `monopoly.exe`,
so the exe works on its own afterwards. Any sound that's missing is just silent.

The first seven are the Yahtzee sounds (already copied in); the last seven are new.

| File name  | When it plays                                                                  | Suggested length |
|------------|--------------------------------------------------------------------------------|------------------|
| `click`    | Confirming a menu choice, toggling a setting, opening the trade editor         | < 0.2 s          |
| `roll`     | Every dice roll (yours, the bots', each round of the turn-order roll-off)      | 0.6 - 1.0 s      |
| `coins`    | Buying in the shop, you buying a property, spending a token                    | < 1 s            |
| `level_up` | Each level gained (results screen, or mid-match after bankrupting a bot)       | 1 - 2 s          |
| `win`      | You win a match                                                                | 1 - 3 s          |
| `lose`     | You go bankrupt and lose the match                                             | 1 - 3 s          |
| `alarm`    | Play session over, break over, 5-minute token wait finished                    | 1 - 3 s          |
| `move`     | A short tick for each space a piece hops (anyone's piece)                      | 0.05 - 0.1 s     |
| `card`     | A Chance or Community Chest card flipping over                                 | 0.3 - 0.6 s      |
| `build`    | A house or hotel going up                                                      | 0.2 - 0.5 s      |
| `cash_in`  | You receive money (passing GO, rent, a card) and anyone's Free Parking jackpot | 0.3 - 0.8 s      |
| `jail`     | Anyone is sent to jail                                                         | 0.5 - 1.2 s      |
| `bankrupt` | Any player goes bankrupt                                                       | 1 - 2 s          |
| `deal`     | A trade goes through, or someone wins an auction                               | 0.4 - 1.0 s      |

Example: `assets/sounds/move.wav`, `assets/sounds/cash_in.mp3`.

`move` plays once per hop, so a long move plays it ten or twenty times in a row:
keep it very short and soft. On Instant bot speed, bots make no dice, move, card
or build sounds at all.
