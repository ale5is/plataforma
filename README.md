<h1 align="center">PavoHorizon</h1>

<p align="center">
  <b>A launcher for <a href="https://github.com/horizon-rust/horizon">Horizon</a> (Minecraft: Java Edition 26.4.1 rewritten in Rust) that plays without a Microsoft account and lets you pick your own jar.</b>
</p>

<p align="center">
  <a href="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml"><b>Windows build artifacts</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#first-run">First run</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="#русский"><b>Русский</b></a>
</p>

<p align="center">
  <a href="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml"><img src="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml/badge.svg" alt="Build"></a>
  <img src="https://img.shields.io/badge/Minecraft-Java%2026.4.1-5D9C3F" alt="Minecraft Java 26.4.1">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-2A2470" alt="Windows, Linux, macOS">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-3B2F7E" alt="MIT"></a>
</p>

<p align="center">
  <img src="docs/media/launcher-play.webp" alt="The launcher's Home page" width="80%">
</p>

## What it is

[Horizon](https://github.com/horizon-rust/horizon) is Minecraft: Java Edition 26.4.1 rewritten in Rust: its own renderer, world, mobs and redstone, compatible with vanilla worlds. This repository is a fork of it where:

- **Offline play stays available.** You can start the game under your own name without signing in. Builds configured with their own Microsoft application can also sign in optionally, verify Java Edition ownership and download Minecraft 26.4.1 directly from Mojang. This is needed for the automatic download and online-mode authentication; it does not remove offline play.
- **Your own skin and cape.** Pick a skin PNG (classic or slim arms) and a cape PNG in Settings → Account: you wear them in single player and on servers that send no skin of their own.
- **You can pick your own jar.** "Choose jar…" takes a `26.4.1.jar` from anywhere: TLauncher, your Downloads folder, a USB stick. Without a choice, the launcher finds it by itself in the folders of the official launcher, TLauncher, Prism, MultiMC, Modrinth, AstralRinth, ATLauncher, GDLauncher, Dawn and SKLauncher.
- **PavoHorizon keeps its identity.** The launcher installs versioned PavoHorizon packages from this repository by their immutable `client@<SemVer>` tags. Each version has its own release and complete Windows x64 package (game client, resource preparer, pinned metadata and required preparer sources); there is no mutable `client` channel or stable-version fallback. GitHub's SHA-256 asset digest is checked for accidental corruption, not treated as a signature. External game builds, including Nightly, appear in Imported only after the user imports them manually.
- **PavoHorizon client.** The Windows client is built from this fork with the PavoHorizon fixes and safety checks; Nightly distributions are available only when imported manually.
- **Unsigned launcher self-updates.** The launcher checks the mutable `launcher` GitHub Release in this repository and installs its `PavoHorizon-windows-x64.zip` when the version in the release title is newer. It uses GitHub's asset SHA-256 digest to detect corruption, not a digital signature; no PavoHorizon launcher signing key is required.
- **A Windows installer** with Start menu and optional desktop shortcuts. Current automated builds are published as GitHub Actions artifacts.

Everything else works as in Horizon: mods, resource packs, instances, servers, playing with friends by invite code.

> Unofficial. Not affiliated with Mojang, Microsoft or the Horizon authors. No Minecraft files are included: the game needs your own copy of Minecraft: Java Edition 26.4.1.

## Install

<p align="center">
  <a href="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml"><img src="https://img.shields.io/badge/Windows%20build%20artifacts-GitHub%20Actions-6C4AE0?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows"></a>
</p>

### Windows

1. Open the [latest successful Windows build](https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml) and download the `PavoHorizon-Setup` artifact from its Artifacts section.
2. **Run it.** If Windows says "Windows protected your PC", click **More info → Run anyway** (the file just isn't code-signed).
3. **Install → Finish.** The launcher opens by itself; its shortcuts are in the Start menu and, if you ticked it, on the desktop.

No administrator rights needed: it installs for your user only, in `%LOCALAPPDATA%\Programs\PavoHorizon`. To remove it: Settings → Apps → PavoHorizon → Uninstall. Your worlds and settings stay.

Currently, automated downloadable builds are provided for Windows. Linux and macOS can be built from source (see below).

## First run

1. **Open PavoHorizon.** On a clean installation, the Home page selects the newest published `client@<SemVer>` release and installs it as the complete, unsigned Windows x64 client. The version is shown in the release title. You do not need to open Versions, choose an external build, or install Horizon Nightly.
2. **Wait for automatic preparation.** After the client package is installed, the launcher downloads the pinned Minecraft 26.4.1 files and Java 25 runtime from Mojang, verifies the files, and prepares the resources, textures and sounds. The client package already includes the verified original exporter classes, so a JDK or `javac` is not required. This download does not require Microsoft sign-in. If you already have a compatible Minecraft installation, you can select it later in Settings instead.
3. **Press "Play".** If you close the launcher during preparation, reopening it resumes setup automatically. The game starts from the installed PavoHorizon folder. Nightly and other external distributions are not used as a base, runtime dependency, or automatic update source.

See [Mojang download setup](docs/descarga-minecraft-mojang.md) for details about the files the launcher prepares.

Your offline name is changed with the player button at the top right; its skin in Settings → Account.

## Download Minecraft from Mojang

The launcher can fetch the version JSON, client JAR, libraries and assets directly from Mojang, verify each file against Mojang's published size and SHA-1, and then run Horizon's normal preparation. It does not use third-party mirrors or bundle Minecraft files. Microsoft sign-in is not required for the download itself. File integrity is still checked against Mojang's published size and SHA-1. Online-mode multiplayer still requires a valid Microsoft account. See [the complete download and setup explanation](docs/descarga-minecraft-mojang.md).

## FAQ

**Will a jar of another version (1.21, say) work?** No. Horizon reproduces 26.4.1 exactly: its data and network protocol are tied to that version. The launcher checks the file's checksum and says so when the jar isn't the right one.

**Preparing cannot find Java.** On a clean setup, the launcher downloads the pinned Java 25 runtime from Mojang. The official PavoHorizon package includes the verified exporter classes, so normal preparation does not need a compiler or JDK. If the runtime download is blocked or incomplete, Home shows the preparation error and lets you retry. A matching JDK is needed only for development builds whose exporter bundle is absent or invalid.

**How do I play with friends?** Pause → Friends gives an invite code; LAN works too. Any server that lets players without an account in (`online-mode=false`) works; online-mode servers (Hypixel and the like) check every player's Minecraft license with Mojang and don't.

**Do other players see my skin?** Skins between players go through Mojang's servers, which only take a licensed account's. On servers for players without an account, set yours with the server's skin command (SkinsRestorer: `/skin <name or link>`): everyone sees that one. The skin and cape you pick in the launcher are the ones you see on yourself where the server gives none.

**Do resource packs work?** Yes, as in Horizon: Options → Resource Packs in the game, or the launcher's resource packs page.

**Prepare says "Missing …\libraries\…" or "asks for an original Minecraft installation".** The jar alone isn't enough: the game also needs the libraries and sounds that come with it. Start version **26.4.1** once in your launcher (TLauncher, Prism, AstralRinth…) until the main menu, then press Prepare again with the jar on "Automatic". A jar you picked by hand takes those files from the launcher folder it is in, or from any launcher that has 26.4.1.

**The launcher doesn't open.** It leaves `launcher-crash.txt` in `%APPDATA%\horizon-launcher` and says what to do. "Creating DXGI factory" means Windows is older than Windows 10 version 1803: update Windows. "Creating DirectX renderer" means the graphics driver is old: the launcher retries without DirectComposition by itself, and if it still doesn't open, update the driver from Intel's, NVIDIA's or AMD's site.

**Where are my worlds?** Where the official Horizon launcher keeps them: both use the same data folder, so worlds, instances and settings are shared.

**How do I update?** The launcher lists releases whose tags begin with `client@`, orders their SemVer versions, and selects the newest published version. It does not use a mutable `client` tag or inspect a stable/prerelease channel flag. GitHub's SHA-256 asset digest is checked after download and again before installation; it detects corruption, not authenticity. The complete package is installed into a separate version folder. External distributions, including Nightly, stay in Imported and are never used as an automatic base or update. Worlds and settings stay.

## Building from source

Windows (needs [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with "Desktop development with C++"):

```powershell
git clone https://github.com/ale5is/plataforma
cd plataforma
powershell -ExecutionPolicy Bypass -File build.ps1
```

`build.ps1` installs Rust when it is missing, finds the Windows SDK's shader compiler `fxc.exe` on any drive, builds the launcher and installs it with shortcuts.

Linux and macOS can be compiled from source with `cargo build --release` after installing the platform dependencies required by GPUI and wgpu. This repository currently publishes its automated downloadable build for Windows only.

## How it differs from Horizon

| | Horizon | PavoHorizon |
|---|---|---|
| Microsoft account | required | not needed |
| Your own skin offline | no | yes, Settings → Account |
| Windows installer | no, a zip | yes, Setup.exe |
| Your own jar file | no, launcher folders only | yes, "Choose jar…" |
| Launcher updates | automatic, from Horizon | automatic from the unsigned `launcher` release after one manual install of the updated launcher (GitHub asset SHA-256 corruption check) |
| The game | Horizon releases | Complete, unsigned PavoHorizon package from a versioned `client@<SemVer>` tag (GitHub SHA-256 integrity check); Minecraft resources prepared from the player's own installation; external builds imported separately |

The launcher's changes: `launcher/src/account.rs` (optional sign-in), `launcher/src/sources.rs` (`from_jar`), `launcher/src/main.rs` (the UI), `launcher/src/backend.rs` (PavoHorizon-only default catalog and unsigned launcher self-updates). In the game: `crates/horizon-protocol/src/frame.rs` (compressed packets as vanilla reads them), `crates/horizon-client/src/skins.rs` (the offline skin). The installer: `packaging/windows/setup.iss`.

## Credits and license

The game and nearly all of the code are [Horizon](https://github.com/horizon-rust/horizon), by Ludovic Marie and the Horizon contributors. MIT license, see [LICENSE](LICENSE). The game's full documentation: [playhorizon.dev/docs](https://playhorizon.dev/docs/).

---

## Русский

**PavoHorizon** — лаунчер для [Horizon](https://github.com/horizon-rust/horizon) (Minecraft: Java Edition 26.4.1, переписанный на Rust) без обязательного аккаунта Microsoft и с выбором своего jar.

<p>
  <a href="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml"><b>Скачать для Windows</b></a> ·
  <a href="#установка">Установка</a> ·
  <a href="#первый-запуск">Первый запуск</a> ·
  <a href="#вопросы">Вопросы</a> ·
  <a href="#what-it-is">English</a>
</p>

### Что это

[Horizon](https://github.com/horizon-rust/horizon) — это Minecraft: Java Edition 26.4.1, заново написанный на Rust: свои рендер, мир, мобы и редстоун, совместимые с ванильными мирами. Этот репозиторий — его форк, в котором:

- **Аккаунт не нужен.** «Играть» запускает игру офлайн под вашим ником, и без аккаунта работает всё: моды, ресурс-паки, шейдеры, сборки, серверы, друзья. Входа через Microsoft в этих сборках нет вообще.
- **Свой скин и плащ.** PNG скина (обычные или тонкие руки) и PNG плаща выбираются в «Настройки → Аккаунт»: они видны на вас в одиночной игре и на серверах, которые не дают свой скин.
- **Можно выбрать свой jar.** Кнопка «Выбрать jar…» берёт файл `26.4.1.jar` откуда угодно: из TLauncher, папки «Загрузки» или с флешки. Без выбора лаунчер сам ищет его в папках официального лаунчера, TLauncher, Prism, MultiMC, Modrinth, AstralRinth, ATLauncher, GDLauncher и Dawn.
- **PavoHorizon сохраняет своё имя и изменения.** Лаунчер устанавливает клиент PavoHorizon только из единственного релиза с тегом `client`; SHA-256 файла от GitHub проверяется для обнаружения повреждений, но не считается цифровой подписью. Полный пакет Windows x64 содержит клиент, подготовщик ресурсов, метаданные и исходники подготовщика; файлы Minecraft в него не входят. Внешние сборки, включая Nightly, остаются отдельно в «Импортированных».
- **Клиент PavoHorizon.** Windows-клиент собирается из этого форка с исправлениями и проверками безопасности PavoHorizon; Nightly можно добавить только вручную в «Импортированные».
- **Установщик для Windows** с ярлыком в меню «Пуск» и необязательным ярлыком на рабочем столе.

Всё остальное — как в Horizon: моды, ресурс-паки, сборки, серверы, игра с друзьями по коду.

> Неофициальный проект, не связан с Mojang, Microsoft и авторами Horizon. Файлов Minecraft здесь нет: игре нужен ваш собственный Minecraft: Java Edition 26.4.1.

### Установка

<p align="center">
  <a href="https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml"><img src="https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20%D0%B4%D0%BB%D1%8F%20Windows-Setup.exe-6C4AE0?style=for-the-badge&logo=windows&logoColor=white" alt="Скачать для Windows"></a>
</p>

**Windows**

1. **[Скачайте `PavoHorizon-Setup.exe`](https://github.com/ale5is/plataforma/actions/workflows/build-windows.yml)**.
2. **Запустите его.** Если Windows покажет «Windows защитила ваш компьютер», нажмите **«Подробнее» → «Выполнить в любом случае»** (файл просто не подписан сертификатом).
3. **«Установить» → «Завершить».** Лаунчер откроется сам; ярлыки — в меню «Пуск» и, если отметили галочку, на рабочем столе.

Права администратора не нужны: установка только для вашего пользователя, в `%LOCALAPPDATA%\Programs\PavoHorizon`. Удалить: «Параметры» → «Приложения» → PavoHorizon → «Удалить». Миры и настройки останутся.

Сейчас готовые автоматические сборки доступны для Windows. Linux и macOS можно собрать из исходников (см. ниже).

### Первый запуск

1. **Откройте PavoHorizon.** При первом запуске лаунчер проверит релиз PavoHorizon только с тегом `client`, возьмёт версию из названия релиза и установит полный неподписанный клиент в отдельную папку. Выбирать Nightly или другую внешнюю сборку не нужно.
2. **Дождитесь автоматической подготовки.** Лаунчер скачает необходимые файлы Minecraft 26.4.1 и среду выполнения Java 25 с серверов Mojang, проверит файлы и подготовит ресурсы, текстуры и звуки. Проверенные классы экспортёров уже входят в пакет PavoHorizon, поэтому JDK и компилятор не нужны. Вход в Microsoft для этой загрузки не требуется.
3. **Нажмите «Играть».** Если подготовка была прервана закрытием лаунчера, при следующем запуске она продолжится автоматически. Если загрузка завершилась ошибкой, Home покажет её и позволит повторить попытку.

Пакет PavoHorizon не содержит Minecraft JAR или проприетарные ресурсы. Они загружаются с Mojang во время подготовки; Nightly не используется ни как база, ни как runtime-зависимость.

Ник для офлайн-игры меняется вверху справа, кнопкой с именем игрока, а его скин — в «Настройки → Аккаунт».

### Вопросы

**Подойдёт jar другой версии, например 1.21?** Нет. Horizon воспроизводит именно 26.4.1, его данные и сетевой протокол привязаны к этой версии. Лаунчер проверяет контрольную сумму файла и, если jar не тот, прямо говорит об этом.

**«Подготовка» не может найти Java.** Обычно лаунчер сам загружает с Mojang среду выполнения Java 25. Официальный пакет PavoHorizon уже содержит проверенные классы экспортёров, поэтому для обычной подготовки компилятор и JDK не нужны. Если загрузка Mojang недоступна или повреждена, Home покажет ошибку; проверьте соединение и повторите подготовку. JDK нужен только для сборок разработки без корректного пакета экспортёров.

**Как играть с друзьями?** Пауза → «Друзья» даёт код приглашения, LAN тоже работает. Подходит любой сервер, который пускает игроков без аккаунта (`online-mode=false`). Серверы с online-mode (Hypixel и подобные) проверяют лицензию каждого игрока у Mojang и не пустят.

**Видят ли другие мой скин?** Скины между игроками раздают серверы Mojang, а туда загружается только скин лицензии. На серверах для игроков без аккаунта ставьте скин командой сервера (SkinsRestorer: `/skin <ник или ссылка>`) — его увидят все. Скин и плащ из лаунчера — те, что вы видите на себе там, где сервер не дал свой.

**Ресурс-паки работают?** Да, как в Horizon: «Настройки → Пакеты ресурсов» в игре или страница ресурс-паков в лаунчере.

**Prepare пишет «Missing …\libraries\…» или «нужна оригинальная установка Minecraft».** Одного jar мало: игре нужны ещё библиотеки и звуки, которые лаунчер скачивает вместе с ним. Один раз запустите версию **26.4.1** в своём лаунчере (TLauncher, Prism, AstralRinth…) до главного меню, потом снова нажмите Prepare с jar на «Автоматически». Выбранный вручную jar берёт эти файлы из папки лаунчера, где он лежит, или из любого лаунчера, где есть 26.4.1.

**Лаунчер не открывается.** Он оставляет `launcher-crash.txt` в `%APPDATA%\horizon-launcher` и пишет, что делать. «Creating DXGI factory» — Windows старше Windows 10 версии 1803: обновите Windows. «Creating DirectX renderer» — старый драйвер видеокарты: лаунчер сам пробует ещё раз без DirectComposition, а если всё равно не открылся, обновите драйвер с сайта Intel, NVIDIA или AMD.

**Где мои миры?** Там же, где у официального лаунчера Horizon: обе программы используют одну папку данных, так что миры, сборки и настройки общие.

**Как обновиться?** Лаунчер перечисляет релизы с тегами `client@...`, сортирует их по SemVer и выбирает самую новую опубликованную версию. Он не использует изменяемый тег `client` и не проверяет канал stable/prerelease. SHA-256 от GitHub проверяется после загрузки и перед установкой: это проверка целостности, а не цифровая подпись. Полный пакет устанавливается в отдельную папку версии. Внешние сборки, включая Nightly, остаются в «Импортированных» и не используются как автоматическая база или обновление. Миры и настройки сохраняются.

### Сборка из исходников

Windows (нужны [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) с «Разработкой классических приложений на C++»):

```powershell
git clone https://github.com/ale5is/plataforma
cd plataforma
powershell -ExecutionPolicy Bypass -File build.ps1
```

`build.ps1` сам поставит Rust, если его нет, найдёт компилятор шейдеров `fxc.exe` из Windows SDK на любом диске, соберёт лаунчер и установит его с ярлыками.

Linux и macOS можно собрать из исходников командой `cargo build --release` после установки системных зависимостей GPUI и wgpu. Сейчас автоматические готовые сборки этого репозитория публикуются только для Windows.

### Чем отличается от Horizon

| | Horizon | PavoHorizon |
|---|---|---|
| Аккаунт Microsoft | обязателен | не нужен |
| Свой скин без аккаунта | нет | да, «Настройки → Аккаунт» |
| Установщик для Windows | нет, zip | да, Setup.exe |
| Свой jar-файл | нет, только папки лаунчеров | да, кнопка «Выбрать jar…» |
| Обновление лаунчера | автоматически, из Horizon | только релизы PavoHorizon с подписью |
| Игра | релизы Horizon | неподписанный клиент PavoHorizon из тега `client` (проверка целостности SHA-256 от GitHub); внешние сборки импортируются отдельно |

Изменения лаунчера: `launcher/src/account.rs` (вход необязателен), `launcher/src/sources.rs` (`from_jar`), `launcher/src/main.rs` (интерфейс), `launcher/src/backend.rs` (каталог PavoHorizon по умолчанию и обновление лаунчера только из подписанных релизов). В игре: `crates/horizon-protocol/src/frame.rs` (сжатые пакеты читаются как в ванилле), `crates/horizon-client/src/skins.rs` (офлайн-скин). Установщик: `packaging/windows/setup.iss`.

### Благодарности и лицензия

Игра и почти весь код — [Horizon](https://github.com/horizon-rust/horizon) от Ludovic Marie и участников проекта. Лицензия MIT, см. [LICENSE](LICENSE). Подробная документация по игре: [playhorizon.dev/docs](https://playhorizon.dev/docs/).
