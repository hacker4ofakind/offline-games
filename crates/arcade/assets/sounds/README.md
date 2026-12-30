# Shared sounds

Every game can play these. Files are `.wav`, `.mp3`, `.ogg` or `.flac`, named exactly as below, and embedded when you
build. A missing one is just silent. A game replaces one by having a file of the same name in its own `assets/sounds/`.

| File name  | When it plays                                               | Suggested length |
|------------|-------------------------------------------------------------|------------------|
| `click`    | Confirming a choice, toggling something                     | < 0.2 s          |
| `roll`     | Dice                                                        | 0.6 - 1.0 s      |
| `coins`    | Buying something, spending a token                          | < 1 s            |
| `level_up` | Each level gained                                           | 1 - 2 s          |
| `win`      | You win a match                                             | 1 - 3 s          |
| `lose`     | You lose a match                                            | 1 - 3 s          |
| `alarm`    | Play session over, break over, 5-minute token wait finished | 1 - 3 s          |
