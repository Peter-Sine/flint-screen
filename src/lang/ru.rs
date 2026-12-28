use super::Texts;

pub static TEXTS: Texts = Texts {
    language: "Русский",

    tools: [
        "Выбор",
        "Стрелка",
        "Кривая",
        "Фигура",
        "Маркер",
        "Текст",
        "Номер",
        "Пиксели",
        "Обрезка",
    ],
    arrows: [
        "Клином",
        "Обычная",
        "Открытая",
        "Двойная",
        "От точки",
        "Линия",
    ],
    shapes: [
        "Прямо\u{ad}угольник",
        "Скруг\u{ad}лённый",
        "Эллипс",
        "Ромб",
        "Треу\u{ad}гольник",
    ],
    lines: ["Сплошная", "Штрихи", "Точки"],
    shape_fills: ["Контур", "Оттенок", "Полная"],
    text_fills: ["Ореол", "Светлая", "Цветная"],
    colors: ["Красный", "Жёлтый", "Зелёный", "Синий", "Чёрный"],
    widths: ["Волосок", "Тонкая", "Средняя", "Толстая", "Жирная"],
    sizes: ["Мини", "Мелкий", "Средний", "Крупный", "Огромный"],
    kind: "Вид",
    line: "Линия",
    fill: "Заливка",
    width: "Толщина",
    size: "Размер",
    opacity: "Плотность",
    color: "Цвет",
    delete: "Удалить",
    duplicate: "Копия",

    save: "Сохранить как…",
    done: "Готово",
    on_clipboard: "В буфере обмена",
    tip_step: "Номер (N). Двойной щелчок по нему меняет число",
    tip_style: "Вид, линия, толщина и плотность",
    tip_undo: "Отменить (Ctrl+Z)",
    tip_redo: "Повторить (Ctrl+Y)",
    tip_save: "Сохранить в файл (Ctrl+S)",
    tip_done: "Скопировать и закрыть (Enter)",
    copied: "Скопировано",
    not_copied: "Не скопировано",
    clipboard_busy: "Буфер обмена занят другой программой. Нажмите Ctrl+C, чтобы повторить.",
    saved_it: "Сохранено",
    saved: |file| format!("Сохранено: {file}"),
    not_saved: |why| format!("Не сохранено: {why}"),

    recent: "Последние",
    click_to_copy: "Щёлкните, чтобы скопировать",
    open_folder: "Открыть папку",
    undo_delete: "Вернуть удалённый",
    copy: "Копировать",
    edit: "Изменить",
    open: "Открыть",
    none_yet: |key| format!("Снимков пока нет. Нажмите {key}, чтобы сделать первый."),
    none_left: "Ничего не осталось. Ctrl+Z вернёт последний удалённый снимок.",
    yesterday: |time| format!("Вчера {time}"),
    months: [
        "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
    ],

    picture: "Снимок",
    video: "Видео",
    record: "Записать",
    stop: "Стоп",
    pause: "Пауза",
    go_on: "Дальше",
    off: "Выкл.",
    starting: "Запуск…",
    paused: "Пауза",
    saving: "Сохранение…",
    play: "Смотреть",
    megabytes: |n| format!("{} МБ", n.replace('.', ",")),
    computer_sound: "Звук компьютера",
    microphone: "Микрофон",
    is_on: "вкл.",
    is_off: "выкл.",
    tip_cancel: "Отмена (Esc)",
    mic_used: |name| format!("Используется: {name}"),
    mic_missing: "Микрофон не найден",
    mic_blocked: "Параметры Windows не разрешают доступ к микрофону",
    bar_hidden: "Эта панель не попадёт в видео",
    no_video: |why| format!("Не удалось ничего записать. {why}"),
    video_cut: |why| {
        format!("Запись прервалась раньше времени, но до этого места сохранена. {why}")
    },
    video_rescued: "Прерванная запись сохранена. Она среди последних снимков и видео.",

    record_video: "Записать видео…",
    stop_recording: "Остановить запись",
    smooth_video: "Более плавное видео (60 кадров в секунду)",
    tray_recording: |key| {
        format!("FlintScreen ведёт запись. {key} или щелчок по значку остановит её")
    },
    capture: "Сделать снимок",
    change_shortcut: "Сменить сочетание клавиш…",
    choose_language: "Язык (Language)",
    like_windows: "Как в Windows",
    start_with_windows: "Запускать вместе с Windows",
    exit: "Выход",
    tray: |key| format!("FlintScreen: {key} — снимок экрана"),
    tray_with_recent: |key| {
        format!("FlintScreen: {key} — снимок экрана, {key} дважды — последние снимки")
    },
    ready: |key| {
        format!("Всё готово. Нажмите {key}, чтобы сделать снимок, или дважды — последние снимки.")
    },
    update_to: |version| format!("Обновить до {version}"),
    update_ready: |version| {
        format!(
            "Вышла версия FlintScreen {version}. Чтобы обновить, щёлкните этот значок правой \
             кнопкой мыши."
        )
    },
    updating: |version| format!("Обновление до {version}…"),
    updated: |version| format!("FlintScreen обновлён до версии {version}."),
    up_to_date: |version| format!("FlintScreen {version} — самая новая версия."),
    update_failed: "Не удалось загрузить обновление, ничего не изменилось. Проверьте подключение к \
                    интернету и попробуйте снова.",
    update_damaged: "Файл обновления загрузился с ошибкой и не был использован, ничего не \
                     изменилось. Попробуйте позже.",
    check_updates: "Проверять обновления каждый день",
    no_capture: "Не удалось сделать снимок экрана.",
    no_copy: "Не удалось скопировать.",
    no_open: "Не удалось открыть.",

    press_shortcut: "Нажмите новое сочетание клавиш",
    esc_keeps: |key| format!("Сейчас: {key}. Esc — оставить."),
    esc_cancels: "Esc — отмена.",
    add_modifier: "Добавьте к этой клавише Ctrl, Alt или Win.",
    shortcut_taken: |key| format!("{key} уже занято. Попробуйте другое."),
    using_other: |want, now| {
        format!(
            "{want} занято другой программой. Пока работает {now}. FlintScreen вернётся к {want}, \
             как только оно освободится."
        )
    },
    using_none: |want| {
        format!(
            "{want} занято другой программой. Пока пользуйтесь значком в области уведомлений. \
             FlintScreen вернётся к {want}, как только оно освободится."
        )
    },
    take_prtsc: "Использовать PrtSc вместо «Ножниц»",
    prtsc_for_us: "Использовать PrtSc для FlintScreen вместо «Ножниц» Windows.\n\
                   «Ножницы» по-прежнему открываются по Win+Shift+S.",
    prtsc_not_ours: |now| {
        format!(
            "PrtSc открывает «Ножницы» Windows. Щёлкните здесь, чтобы использовать его для \
             FlintScreen. А пока нажимайте {now}."
        )
    },
    key_space: "Пробел",
    key_other: |n| format!("клавиша {n}"),

    install: |version, dir| {
        format!(
            "Установить FlintScreen {version}?\n\nПапка: {dir}\n\nПрограмма будет запускаться вместе \
             с Windows. Это можно отключить в меню её значка в области уведомлений."
        )
    },
    data_comes: "Ваши настройки, последние снимки и видео будут перенесены.",
    renamed: |version| {
        format!(
            "Flint теперь называется FlintScreen. Обновить до версии {version}?\n\nВаши настройки и \
             последние снимки будут перенесены, а старая версия удалена."
        )
    },
    update: |version| format!("Обновить FlintScreen до версии {version}?"),
    update_from: |from, to| format!("Обновить FlintScreen с версии {from} до {to}?"),
    again: |version| format!("FlintScreen {version} уже установлен. Установить ещё раз?"),
    go_back: |now, to| {
        format!("Установлена более новая версия FlintScreen, {now}. Вернуться к {to}?")
    },
    data_stays: "Настройки, последние снимки и видео сохранятся.",
    setup_unreadable: |why| format!("Не удалось прочитать файл установки. {why}"),
    install_failed: |why| format!("Не удалось установить FlintScreen. {why}"),
    data_failed: |dir, why| {
        format!("FlintScreen установлен, но не всё удалось перенести из папки {dir}. {why}")
    },
    start_failed: |why| format!("FlintScreen установлен, но не запустился. {why}"),
    register_failed: "FlintScreen установлен, но его не удалось добавить в меню «Пуск» или в \
                      список установленных приложений.",
    shortcut_info: "Сделать снимок экрана",
    not_installed: "Эта копия FlintScreen не установлена, поэтому удалять нечего. Её файлы можно \
                    просто стереть.",
    uninstall: "Удалить FlintScreen?",
    erase: "Удалить также настройки FlintScreen, последние снимки и видео?\n\nОтменить это будет \
            нельзя.",
    delete_failed: |file, why| format!("Не удалось удалить {file}. {why}"),
    uninstalled: "FlintScreen удалён.",
    still_running: "FlintScreen ещё работает. Закройте его через значок в области уведомлений и \
                    попробуйте снова.",
    no_folder: |why| format!("Windows не сообщила, где хранятся программы. {why}"),
};
