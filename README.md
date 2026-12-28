# th08-web

Порт декомпиляции Touhou 8 ([N0zoM1z0/th08](https://github.com/N0zoM1z0/th08) на основе
[GensokyoClub/th08](https://github.com/GensokyoClub/th08), MIT) на Rust/WebAssembly.
Неофициальный проект, не связан с авторами декомпиляций и Team Shanghai Alice.

**Это не играбельная игра.** Сейчас можно открыть свой `th08.dat`, распаковать файлы, посмотреть ANM-анимации и запустить
предпросмотр уровня: волны врагов и пули по настоящим ECL-скриптам.

В предпросмотре игрок — временная заглушка: скорость, хитбокс и урон выстрела придуманы и не взяты из оригинала.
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
| AnmManager | частично: загрузка ANM, ExecuteScript, 2D-отрисовка. Нет 3D, текста, поверхностей, внешних текстур |
| EclManager, EclRun, EclOperands, EclDependencies | перенесены без эффектов, предметов, звука и диалогов |
| EclExIns | не начат (спецэффекты отдельных боссов) |
| EnemyManager, EnemyManagerUpdate, EnemyTimeline | частично: нет предметов, эффектов, маркеров боссов, шлейфов |
| BulletManager | частично: пули и лазеры без звука, предметов и отмены бомбой |
| GameManager | только сложность, ранг, границы поля, счёт |
| Player | **заглушка, не порт** |
| Supervisor | только ZunTimer |
| Global | частично: Chain, FileSystem, Rng, углы |
| utils, Float3, ZunMath, ZunColor, ZunResult, ZunBool, inttypes | перенесены (нужное подмножество) |
| main | заменён веб-точкой входа |
| th08 | здесь `Globals`: все `g_*` в одной структуре, плюс `DrawList` |
| Player (настоящий), ItemManager, EffectManager, Background, Spellcard, Gui, AsciiManager, TitleScreen, ResultScreen, звук, реплеи и прочее | не начаты |

Частота кадров фиксирована, `framerateMultiplier` всегда 1. Совпадение с оригиналом кадр в кадр
(реплеи) не проверялось.

## Сборка

GitHub Actions (`.github/workflows/build.yml`) запускает тесты и кладёт сайт в артефакт `th08-web`.
Локально: распакуйте артефакт и выполните `python3 -m http.server`.
