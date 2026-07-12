# nztool oar

[English](README.md)

**Макро-утилита для [One-armed Robber](https://store.steampowered.com/app/2551020/Onearmed_robber/) (OAR).** Горячие клавиши и автоматизации с графическим интерфейсом. Только Windows.

Текущая версия: **3.5.0**

<img width="680" height="560" alt="image" src="https://github.com/user-attachments/assets/934d5d6d-54c0-42f2-b376-1f041fe031fc" />


---

## Что это

nztool oar это десктопное приложение на Rust с интерфейсом egui. Оно:

- слушает назначенные клавиши и кнопки мыши;
- запускает макросы **только когда в фокусе `OAR-Win64-Shipping.exe`** (если включён *Only OAR Window*);
- сохраняет настройки в `%APPDATA%\nzconfig\`;
- проверяет обновления на [GitHub Releases](https://github.com/n3vzery/nztool_oar/releases) и открывает официальную страницу релиза для ручной загрузки.

---

## Быстрый старт

### Скачать готовый билд

1. Откройте [Releases](https://github.com/n3vzery/nztool_oar/releases/latest).
2. Скачайте `nztool_oar.exe`.
3. Запустите от обычного пользователя (права администратора не нужны).
4. При первом запуске приложение создаст конфиг в `%APPDATA%\nzconfig\config.json`.

### Минимальная настройка перед игрой

1. Запустите OAR и выставьте разрешение / монитор.
2. В nztool oar откройте вкладку **Advanced** (⚙) → **Monitor & Window**:
   - **Monitor ID**: монитор, на котором запущена игра (`1` = первый монитор).
   - При необходимости подстройте **Y Offset** для макросов (см. раздел **Функции** ниже).
3. На вкладке **Main** (🏠) для каждой нужной функции:
   - нажмите **bind** и назначьте клавишу или кнопку мыши;
   - включите переключатель справа.
4. Убедитесь, что **Only OAR Window** включён, чтобы макросы не срабатывали в других приложениях.

> **Важно:** функция остаётся включённой только если ей назначен бинд. Без бинда переключатель автоматически выключается.

---

## Интерфейс

| Вкладка | Назначение |
|---------|------------|
| **Main** (🏠) | Все макросы, пресеты, кнопки KILL/OPEN OAR, проверка обновлений |
| **Advanced** (⚙) | Монитор, координаты, тайминги, тема, тонкая настройка |

### Назначение бинда

1. Нажмите **bind** у нужной функции. Поле покажет `...`.
2. Нажмите клавишу или кнопку мыши:
   - клавиатура: `A`-`Z`, `0`-`9`, `F1`-`F12`, `Space`, `Esc`, стрелки и другие;
   - мышь: **Middle**, **Mouse 4**, **Mouse 5**.
3. Нажмите `Esc` во время назначения, чтобы отменить.
4. Кнопка **×** сбрасывает бинд и отключает функцию.

### Типы макросов

| Тип | Поведение |
|-----|-----------|
| **One-shot** | Одно нажатие бинда, макрос выполняется один раз |
| **Toggle** | Нажатие включает/выключает; работает, пока не выключите снова |

---

## Все функции

### Hacking Device

Три варианта одного макроса: курсор перемещается в центр экрана плюс смещение по Y, отправляется серия кликов через `PostMessage`, затем выполняется финальное действие.

| Функция | Что делает |
|---------|------------|
| **Click mtd** | После взлома: вернуть курсор и отправить обычный клик ЛКМ |
| **Jump mtd** | После взлома: нажать **Space** (прыжок) |
| **Esc mtd** | После взлома: двойное нажатие **Esc** |

Настройки: **Advanced** → *Hacking Device Offsets* (Click / Jump / Esc Y Offset) и *Hacking Timing* (задержка, число PostMessage, задержка двойного Esc).

---

### Menu / Navigation

| Функция | Что делает |
|---------|------------|
| **Tips Skip** | Перемещает мышь к кнопке пропуска подсказок и кликает |
| **Restart** | `Esc`, пауза, клик по кнопке рестарта |
| **Quick Exit** | `Esc`, затем два клика по заданным координатам (быстрый выход из игры/меню) |

Настройки: *Menu & Navigation Offsets* (Tips Skip Y, Restart Y) и *Navigation Timing & Coordinates* (задержки, координаты Quick Exit, Block Input).

---

### Clicking & Item Macros

| Функция | Тип | Что делает |
|---------|-----|------------|
| **Auto Clicker** | Toggle | Пока зажата ЛКМ, спамит клики или выбранную клавишу с заданной задержкой |
| **Double Click** | One-shot | Отправляет двойной (или N-кратный) залп ЛКМ/ПКМ |
| **Keep Item Clicker** | Toggle | Удерживает ЛКМ или ПКМ, пока режим активен |
| **Hold Item Bug** | One-shot | Зажать ЛКМ → `Esc` → отпустить → `Esc` (баг удержания предмета) |
| **Fast Loadout** | One-shot | Прокрутка колёсика мыши + клик (быстрая смена лодаута) |
| **Gangsta Grip** | One-shot | Зажать ЛКМ → `Esc` → цифра слота (1-3) → `Esc` |

Настройки: **Advanced** → *Spam & Click Macros*: режим Auto Clicker (Mouse/Keyboard), задержка, метод клика (SendInput / PostMessage), кнопки Double Click и Keep Item, цифра Gangsta Grip.

**Подробнее про Auto Clicker:**
- **Mouse**: клики через SendInput или PostMessage (PostMessage поддерживает несколько кликов за тик).
- **Keyboard**: спам выбранной клавиши (`E`, `F`, `Space`, `Q`, `R`, `C`, `V`, `G`, `Tab`).
- Активируется биндом; работает, пока зажата ЛКМ и режим включён.

---

### Movement

| Функция | Тип | Что делает |
|---------|-----|------------|
| **Bhop** | Toggle | Пока зажат Space, быстро тапает Space (банни-хоп) |
| **No Fall Damage** | One-shot | Двойной `Esc` с настраиваемой задержкой |
| **Shift Toggle** | One-shot / on Shift | Переключает зажатый/отпущенный Shift. Лучше привязать к Shift |

Настройки: *Movement*: Bhop Tap Interval, No Fall Damage Delay.

---

### System

| Функция | Тип | Что делает |
|---------|-----|------------|
| **Toggle All Macros** | Toggle | Временно отключает **все** макросы. На вкладке Main показывает `ALL MACROS DISABLED` красным |

---

## Дополнительные возможности

### Пресеты

На **Main** → карточка **Options**:
- **Select Preset**: загрузить сохранённый профиль настроек;
- **New Preset Name** + **Create**: сохранить текущие настройки;
- **Delete**: удалить выбранный пресет.

Файлы пресетов: `%APPDATA%\nzconfig\presets\*.json`

### Темы

**Advanced** → карточка **Theme**: 29 пресетов, включая Default, Lime, Gruvbox, Amber, Ice, Czar, Nord, Sakura, Forest, Midnight, Rose, Sunset, Ocean, Dracula, Monokai, Catppuccin Mocha, Tokyo Night, One Dark, Solarized, GitHub Dark, Synthwave, Material, Everforest, Kanagawa Wave, Kanagawa Dragon, Rose Pine, Midnight Frost, Night Owl, Iceberg, или Custom (свои цвета).

### Разное (вкладка Main)

| Кнопка / опция | Описание |
|----------------|----------|
| **KILL OAR** | Принудительно завершает `OAR-Win64-Shipping.exe` |
| **OPEN OAR** | Запускает игру через Steam (`steam://launch/2551020`) |
| **CHECK UPDATES** | Проверяет GitHub на новый релиз |
| **Only OAR Window** | Макросы работают только когда OAR в фокусе |
| **System Timing** | Polling Interval и Focus Cache TTL (продвинутые настройки) |

Вкладка **Advanced** → **Monitor & Window**:

| Опция | Описание |
|-------|----------|
| **Allow Duplicate Binds** | По умолчанию выкл. Если включить, несколько макросов могут использовать одну клавишу, и при нажатии сработают все привязанные макросы |

### Автообновление

При запуске приложение проверяет последний релиз на GitHub. Если версия новее, открывает официальную страницу релиза для ручной загрузки.

### Режим разработчика

В **Advanced** → *Gangsta Grip Digit* введите `6969`, чтобы открыть **Developer Tools**:
- **Enable Click Debugging**: логировать координаты кликов в консоль;
- **Open Log Directory**: открыть `%APPDATA%\nzconfig\`.

---

## Файлы и пути

| Путь | Содержимое |
|------|------------|
| `%APPDATA%\nzconfig\config.json` | Основной конфиг |
| `%APPDATA%\nzconfig\presets\` | Пресеты |
| `%APPDATA%\nzconfig\nztool.log` | Лог приложения |

Кнопки **Save / Load / Default** на вкладке Advanced сохраняют, загружают и сбрасывают конфиг.

---

## Сборка из исходников

Проект собирается **только на Windows x64**. Linux и macOS не поддерживаются (`windows`, `rdev`, WinAPI hooks).

### 1. Установить инструменты

| Компонент | Зачем |
|-----------|-------|
| [Rust](https://rustup.rs/) **1.85+** | В `Cargo.toml` указано `edition = "2024"` |
| **Visual Studio Build Tools** с *Desktop development with C++* | Линковка `x86_64-pc-windows-msvc` |
| **Windows 10/11 SDK** | `rc.exe` для иконки и манифеста (`build.rs`) |

Установка Rust (PowerShell):

```powershell
winget install Rustlang.Rustup
rustup default stable
rustup target add x86_64-pc-windows-msvc
```

После установки VS Build Tools перезапустите терминал и проверьте:

```powershell
rustc --version
cargo --version
```

### 2. Клонировать репозиторий

```powershell
git clone https://github.com/n3vzery/nztool_oar.git
cd nztool_oar
```

### 3. Сборка

**Обычный release-билд:**

```powershell
cargo build --release
```

Результат: `target\release\nztool_oar.exe`

**Release-билд с SHA256 (для GitHub Releases):**

```powershell
.\build_release.ps1
```

Скрипт:
1. читает версию из `Cargo.toml`;
2. запускает `cargo build --release`;
3. считает SHA256;
4. копирует `nztool_oar.exe` и `nztool_oar.exe.sha256` в `dist\`.

**Автоматический GitHub Release (рекомендуется):**

Пуш тега версии в [nztool_oar](https://github.com/n3vzery/nztool_oar) запускает [GitHub Actions](.github/workflows/release.yml). Workflow собирает релизный бинарник, создаёт `nztool_oar.exe.sha256` (64 hex-символа в нижнем регистре, без перевода строки в конце) и прикрепляет оба файла к GitHub Release. Пользователь загружает обновления вручную с официальной страницы релиза.

```powershell
# 1. Поднять version в Cargo.toml, закоммитить, запушить main в оба remote
git push origin main
git push prod main

# 2. Тег и пуш в prod (публичный репозиторий релизов)
git tag v3.4.3
git push prod v3.4.3
```

Тег должен совпадать с `Cargo.toml` (например, тег `v3.4.3` → `version = "3.4.3"`).

### 4. Запуск собранного бинарника

```powershell
.\target\release\nztool_oar.exe
```

### Структура проекта

```
nztool_oar/
├── Cargo.toml          # зависимости и версия
├── build.rs            # компиляция app.rc (иконка, манифест)
├── build_release.ps1   # локальный release + SHA256 + dist/
├── .github/workflows/  # CI: пуш тега -> сборка релиза на Windows
├── src/
│   ├── main.rs         # точка входа, окно egui
│   ├── ui.rs           # интерфейс
│   ├── hooks.rs        # глобальные хуки клавиатуры/мыши
│   ├── worker.rs       # логика макросов
│   ├── state.rs        # конфиг, пресеты, фокус OAR
│   ├── features.rs     # ID функций и бинды
│   ├── update.rs       # проверка релиза на GitHub
│   └── utils.rs        # логирование
└── .cargo/config.toml  # линкер: rust-lld (быстрее линковка)
```

### Частые проблемы при сборке

| Проблема | Решение |
|----------|---------|
| `linker not found` / `LINK : fatal error` | Установите VS Build Tools с C++ и Windows SDK |
| `rc.exe not found` | Установите Windows SDK; `build.rs` ищет стандартные пути |
| Ошибка про `edition 2024` | Обновите Rust: `rustup update stable` |
| Антивирус блокирует exe | Добавьте `target\` или `dist\` в исключения (ложное срабатывание на макросы/хуки) |

### Debug-сборка

```powershell
cargo build
```

Результат: `target\debug\nztool_oar.exe` (без strip, файл больше).

---

## Поддержать проект

Если утилита вам полезна, можно [поддержать автора](https://app.lava.top/n3vzery?tabId=donate).

---

## Лицензия

Распространяется под [GNU GPL v3](LICENSE).

---

## Автор

[n3vzery](https://github.com/n3vzery)
