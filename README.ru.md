[![Скачать nztool_oar.exe](https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%BC-nztool__oar.exe-brightgreen?style=for-the-badge&logo=windows)](https://gitlab.com/n3vzery/nztool_oar/-/releases/permalink/latest/downloads/nztool_oar.exe)

# nztool oar

[English](README.md)

Небольшая утилита, которую я написал для себя под [One-armed Robber](https://store.steampowered.com/app/2551020/Onearmed_robber/): горячие клавиши, кликеры и спидран-таймер. Rust + egui, работает через WinAPI, без инжекта DLL. Только Windows x64.

Текущая версия: [![Последний релиз](https://gitlab.com/n3vzery/nztool_oar/-/badges/release.svg)](https://gitlab.com/n3vzery/nztool_oar/-/releases)

<img width="680" height="560" alt="image" src="https://github.com/user-attachments/assets/243a74ab-ce43-4fb8-b8b5-12ca7900f3c8" />

## Скачать и запустить

Скачай `nztool_oar.exe` из [Releases](https://gitlab.com/n3vzery/nztool_oar/-/releases) (GitLab, Codeberg или GitHub, файл на всех трех одинаковый). Установщика нет, права админа не нужны, просто запускаешь exe.

Запусти игру и утилиту, нажми **bind** у нужного макроса, задай клавишу и включи тумблер. Макросы срабатывают только когда окно игры в фокусе, так что в Discord или браузер ничего случайно не нажмется.

## Что внутри

- **Hacking Device** - ставит курсор в центр, прокликивает мини-игру и заканчивает кликом, прыжком или двойным Esc. Если на твоем экране курсор попадает мимо центра, поправь Y Offset в настройках.
- **Спидран-таймер** - читает время из памяти игры, стартует после экрана загрузки или с первого движения, останавливается на экране результата и показывает то же время, что и сама игра. Есть прозрачный оверлей поверх игры, клики проходят сквозь него.
- **Кликеры** - автокликер (работает, пока держишь ЛКМ), double click, save item, keep item, fast loadout, gangsta grip.
- **Движение** - bhop, shift toggle, no fall damage.
- **Кнопки для ленивых** - убить OAR, если игра зависла, открыть OAR, открыть OBS.
- **Patch OAR** - мод Classic Maps переехал в отдельный проект [nzbuild_oar](https://gitlab.com/n3vzery/nzbuild_oar). Кнопка в утилите просто открывает его страницу.

## Пресеты

Конфиги хранятся пресетами в `%APPDATA%\nzconfig\presets\`. Пресетом можно поделиться текстовым кодом: выбери пресет, нажми **Copy code** и отправь строку `NZCFG1:...` другу. Он вставит ее в поле импорта и нажмет **Apply**, пресет появится у него в списке под тем же именем. Его текущие настройки при этом не трогаются.

## Остальное

- 38 цветовых тем плюс своя настраиваемая, фон картинкой или GIF, если хочется покрасивее.
- Обновления: кнопка **CHECK UPDATES** смотрит GitLab, Codeberg и GitHub и берет версию поновее (режим Auto). В настройках можно закрепить одно зеркало.
- Конфиг: `%APPDATA%\nzconfig\config.json`, лог: `%APPDATA%\nzconfig\nztool.log`. Если что-то сломалось, смотреть сначала в лог.

## Сборка из исходников

Нужны Rust 1.85+ (тулчейн `x86_64-pc-windows-msvc`), Visual Studio Build Tools с C++ workload и Windows SDK.

```powershell
git clone https://gitlab.com/n3vzery/nztool_oar.git
cd nztool_oar
cargo build --release
```

Готовый exe будет в `target\release\nztool_oar.exe`.

## Донаты

- **USDT (TRC20)**: `TBDtLigEyPxVyRsbPvbS3Wpq33ZQ3ErrcQ`
- **ETH**: `0xE842619E0AfF13F6440d6a2813a36273265fd7C8`
- **BTC**: `bc1qajqs67eut9zjm2s07rpxkp0xqynchmhuu4vprs`

## Лицензия

AGPL-3.0, см. [LICENSE](LICENSE).

Автор: [nevzery](https://gitlab.com/n3vzery)
