# th08-web

Порт декомпиляции Touhou 8 ([GensokyoClub/th08](https://github.com/GensokyoClub/th08), MIT, © KSS) на Rust/WebAssembly.
Неофициальный проект, не связан с авторами декомпиляции и Team Shanghai Alice.

**Это не играбельная игра.** Сейчас можно открыть свой `th08.dat` и распаковать из него файлы.
В репозитории только код, ассетов нет.

## Правила переноса

- Имена файлов, классов и функций как в оригинале (`src/pbg/Lzss.cpp` → `src/pbg/Lzss.rs`).
- Причуды оригинала сохраняются и отмечаются комментарием.
- Отличия из-за Rust и браузера: указатели заменены на срезы и индексы, статические буферы LZSS стали полями,
  файловая система находится в памяти, критические секции убраны (один поток).

## Состояние

| Файл | Состояние |
|---|---|
| pbg/Lzss, pbg/PbgArchive, pbg/PbgFile | перенесены |
| pbg/PbgMemory | не нужен в Rust |
| Global | частично: Chain, FileSystem, Rng, углы. Нет Controller, GameErrorContext, ZunMemory |
| utils, Float3, ZunMath, ZunColor, ZunResult, ZunBool, inttypes | перенесены (нужное подмножество) |
| main | заменён веб-точкой входа |
| Supervisor, AnmManager, AsciiManager, Gui, TitleScreen, ResultScreen, GameManager, звук и прочее | не начаты |
| Player, BulletManager, EnemyManager, EffectManager, Background | в исходнике пока в основном каркас |

## Сборка

GitHub Actions (`.github/workflows/build.yml`) запускает тесты и кладёт сайт в артефакт `th08-web`.
Локально: распакуйте артефакт и выполните `python3 -m http.server`.
