# Sound effects

Drop sound files here, named exactly as below (`.wav`, `.mp3`, `.ogg` or `.flac`),
then rebuild with `cargo build --release`. They are embedded into `yahtzee.exe`,
so the exe works on its own afterwards. Any sound that's missing is just silent.

| File name  | When it plays                                                    | Suggested length |
|------------|------------------------------------------------------------------|------------------|
| `click`    | Confirming a menu choice, holding / releasing a die              | < 0.2 s          |
| `roll`     | Every dice roll (yours and the bot's)                            | 0.6 - 1.0 s      |
| `score`    | Writing points into a box                                        | < 0.5 s          |
| `yahtzee`  | Five of a kind appears                                           | 1 - 2 s          |
| `bonus`    | Reaching 63 in the left section (+35 bonus)                      | 1 - 2 s          |
| `win`      | You win a match                                                  | 1 - 3 s          |
| `lose`     | You lose a match                                                 | 1 - 3 s          |
| `level_up` | Each level gained on the results screen                          | 1 - 2 s          |
| `coins`    | Buying in the shop, spending a token, using a +10 min item       | < 1 s            |
| `alarm`    | Play session over, break over, 5-minute token wait finished      | 1 - 3 s          |

Example: `assets/sounds/roll.mp3`, `assets/sounds/level_up.wav`.
