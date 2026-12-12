# Zewnętrzne zależności: tylko to, co nadal nie jest naprawione

Stan na gałęzi `fxes` zelazo i imagię 0.2.0. Poprawione rzeczy (hover węzłów tylko od kółka, `Harness::wait_until`, `assert_no_visual_change`, Alt/Meta w `Modifiers`, `Button::align`, `dialog_with_width`, crate-parasol `zelazo`) zostały stąd usunięte. Plik jest żywą listą: gdy coś zostanie naprawione, wpis znika. Najpierw zelazo i imagia (to Twoje), na końcu pozostałe zależności z obejściami, bo tam poprawka idzie długą drogą. Surowe notatki: `tmp/ZELAZO_NOTES.md`.

## zelazo

### Priorytety

1. **Przycisk tylko z ikoną.** `Button::with_icon` zawsze dodaje etykietę i odstęp, więc przyciski paska narzędzi i zamknięcia karty czyszczą dzieci przez `map_node` i wstawiają glif. Propozycja: `button(..).icon_only(icon)` z nazwą jako dostępną nazwą i tooltipem.
2. **Zdarzenie zakresu widocznych elementów z `virtual_list`** (`on_visible(|range| Msg)`). Żeby ładować miniatury tylko dla widocznych, widok zapisuje geometrię do `Arc<Mutex<..>>` (efekt uboczny w `view`), a `on_scroll` wysyła wiadomość, która ją odczytuje. Zmiana rozmiaru okna bez przewijania nie odświeża zakresu.
3. **Wirtualizowana siatka (`virtual_grid`)** z `scroll_to` po indeksie. Teraz: `virtual_list` wierszy po N komórek, N z `cx.viewport(..).width`, ręczne przeliczanie ruchów strzałkami i przewijania.
4. **`Task::stream` / łatwiejszy `Inbox`.** `Task::run` daje jedną wiadomość; postęp i partie wyników wymagają `Inbox` utworzonego przed `run_app` i podpiętego w domknięciu `prepare` przez `runtime_mut().listen(..)`. Nieoczywiste z dokumentacji.
5. **Schowek plików i przeciąganie na zewnątrz.** `Platform` ma tylko schowek tekstowy (kopiuję `file://` jako tekst, więc nie wkleję plików do innego menedżera: brak `text/uri-list` i `x-special/gnome-copied-files`). Brak źródła przeciągania poza okno (jest tylko `on_files` z zewnątrz).
6. **Tabela do menedżera plików**: `table` nie ma ikon w komórkach, zaznaczania wielu wierszy, własnych wierszy z wirtualizacją ani prawdziwego zdarzenia zmiany szerokości kolumny. Zbudowane ręcznie z `virtual_list` + własny nagłówek (sortowanie ze strzałką, uchwyt zmiany szerokości).
7. **`tabs` w wariancie "sam pasek" z przyciskiem zamykania i ikonami.** Widget owija zawartość w panel z paddingiem; napisałem własny pasek (`Role::Tab`).
8. **Wewnętrzny drag and drop po stronie celu.** `on_drag` + `on_drop` na węźle źródłowym wystarczają do przeniesienia zaznaczonych wierszy na drugi panel lub folder (`Msg::DragEnd`), ale brakuje zdarzeń celu (enter/leave/drop z payloadem), więc nie ma podświetlenia celu, a pozycje trzeba liczyć z geometrii (`Drop` ma x/y względem węzła źródłowego). Brak ducha przeciąganego elementu. `on_drop` bez `on_drag` na tym samym węźle nigdy nie dostaje zdarzenia (trzeba dodać pusty `on_drag`), a dokumentacja o tym milczy.
9. **Zdarzenia przeciągania dla gumki zaznaczenia.** `Drag` nie niesie modyfikatorów (Ctrl trzeba zapamiętać z `on_pointer_down`), brak `on_drag_start`/`on_drag_end` z pozycją; punkt startu wychodzi jako `(x - dx, y - dy)` z pierwszego `Drag`, a w harnessie `press_down(Selector::Point)` nie ustawia poprzedniej pozycji wskaźnika (test musi najpierw poruszyć wskaźnik). Brak gotowego widgetu `selection_band`.
10. **Błąd `E-RENDER-003` w długim eksploratorze.** `explorer_many_seeds` (ignorowany) kończy się na przypadkowym seedzie komunikatem `repainting N regions gave M different pixels than a full render` (2-8 pikseli przy y=217, dół zaznaczonego wiersza paska bocznego). Pojedynczy seed osobno przechodzi, więc zależy od historii hover/focus (śledzenie uszkodzeń). Powtórzenie: `EXPLORE_SEED=132 cargo test -p mykrut explorer_many_seeds -- --ignored` przechodzi, pełny przebieg 126..170 nie.
11. **Czcionki.** Wbudowane nie mają CJK ani emoji; test z `日本語.txt` daje `MissingGlyph` i puste prostokąty, a w prawdziwym oknie fallback działa tylko, gdy użytkownik ma takie czcionki systemowe. Dla menedżera plików widoczne od razu. Przydałby się jawny fallback (fontconfig) albo opcjonalny mały pakiet Noto. Do tego `ICU4X data error: No segmentation model for complex script: Chinese/Japanese` jest drukowane na stdout/stderr przy każdym renderze takiej nazwy: powinno iść przez `log` i najwyżej raz na proces.

### Pozostałe braki widgetów i okna

- **Tekst zawija się domyślnie**, także w komórce wiersza o stałej wysokości (nazwa pliku z 200 znakami robi komórkę 120 px w wierszu 28 px). Każdą jednoliniową komórkę trzeba jawnie oznaczyć `text_overflow(Ellipsis)`. Rozsądniejszy byłby domyślny `Clip`/`Ellipsis` w kontenerze o stałej wysokości albo ostrzeżenie z podpowiedzią. Podobnie etykieta przycisku nie skraca się, gdy brakuje miejsca (po zwężeniu kolumny uchwytem etykieta nagłówka wychodziła poza pudełko, `W-LAYOUT-003`; musiałem dodać `overflow_x: Clip` i `Ellipsis` ręcznie).
- **Brak przycinania tekstu do N linii**; nazwy w siatce są jednowierszowe z wielokropkiem (w starej aplikacji były dwuliniowe).
- **Domyślne podświetlenie zaznaczonego `ListItem` w ciemnym motywie** (`surface-selected`) było prawie niewidoczne, musiałem jawnie dać `color::SELECTION`. Nie sprawdzone ponownie na `fxes`.
- **Klucze są globalne w oknie.** Dwa panele z tą samą listą wymusiły prefiksy `t{n}-` w każdym kluczu wiersza i komórki. Przydałoby się `Element::scope(prefiks)` (automatyczne prefiksowanie potomków).
- **`split_view` nie ma minimalnego rozmiaru wynikającego z zawartości**: zbyt wąski panel daje diagnostyki przepełnienia, `MIN_PANE` dobrałem ręcznie i dołożyłem `Overflow::Clip`.
- **Brak `Task::set_title`** (tytuł okna nie pokaże bieżącej ścieżki) oraz zdarzeń pozycji i maksymalizacji okna.
- **`insert_child`**: warunkowy pasek (wyszukiwanie) wymusił budowanie dzieci roota z listy; `with_children(Option<Element>)` działa, bo `Option` jest `IntoIterator`, ale trzeba na to wpaść.
- **Skróty do układu**: do prostego "rozciągnij i przytnij" potrzebny był własny helper `fill()` (grow=1, basis=0, min_size=0). Brakuje `.grow()`, `.width(px)`, `.padding(x)` na `Element` i `Element::text(..).ellipsis()`; `LayoutStyle`, `Edges`, `Size<Dimension>` są gadatliwe.
- **Szerokość kroku Ctrl+plus**: `Key::Char('+')` wymaga ręcznego dopasowania także `'='`.
- **`on_scroll` na węźle o niewłaściwej roli** (np. `Group`) daje `EventNotSupportedByRole`, co w testach jest błędem; komunikat nie mówi, które role są dopuszczalne (`role_accepts` jest w API, warto go przywołać w podpowiedzi).
- **`cx.size(key)` zwraca `None` do pierwszej klatki z layoutem**; w testach najpierw `h.rect(..)`, inaczej wartości zależne od rozmiaru (np. zapis rozmiaru okna) są puste.

### Harness i testowanie

- **`sweep_poses` z pozą `Pressed` zmienia stan aplikacji**: po sweepie węzeł `breadcrumbs` zniknął, bo wciśnięcie ścieżki nawiguje i nie jest cofane (dokumentacja mówi "taking each pose back"). W mykrut sweep tylko dla `Hovered` i `Focused`.
- **Eksplorator naciska Delete/Backspace na sfokusowanych węzłach**, więc aplikacja na prawdziwych plikach potrzebuje "więzienia" (u mnie `cfg(test)` w `Tab::navigate`); `Element::destructive` nie obejmuje skrótów na korzeniu. Warto opisać ten wzorzec w dokumentacji eksploratora.
- **Timery w harnessie**: `Task::timer`/`after` nie odpalają się w `settle()`, trzeba `h.advance(ms)`; warto dopisać do GUIDE przy opisie `settle`.
- **`press_down(Selector::Point)` nie ustawia poprzedniej pozycji wskaźnika** (patrz pkt 9), więc pierwszy `drag_to` ma `dx = dy = 0`.
- **Pułapka z logowaniem**: `tracing_subscriber::fmt` domyślnie pisze na stdout, co psuje protokół JSON-RPC; trzeba `with_writer(stderr)`. Warto dopisać do GUIDE (BEST_PRACTICES to ma, GUIDE nie).
- **Wayland a środowisko procesu**: komunikat winita przy braku gniazda ("os error at .../wayland/event_loop/mod.rs:89: Could not find wayland compositor") nie mówi, że szuka go w `XDG_RUNTIME_DIR`/`WAYLAND_DISPLAY`. Do odtworzenia wystarczył `weston --backend=headless --socket=wl-test`; warto opisać to w dokumentacji testów okna (obecnie tylko Xvfb).

### docs/BEST_PRACTICES.md: czego brakuje lub co jest nieprecyzyjne

- **Wzorzec "mock za cechą (trait)" zakłada usługi zwracające `Snapshot`.** Menedżer plików ma dysk jako usługę, ale mock "w pamięci" oznaczałby własny VFS; sensowniejsza jest tymczasowa piaskownica na prawdziwym systemie plików z przekierowanym HOME/XDG (zrobione w mykrut). Warto dopisać ten wariant jako alternatywę wraz z wymaganym zabezpieczeniem (odmowa nawigacji poza piaskownicę, test binarny, że prawdziwy HOME nie został ruszony, zostawienie `XDG_RUNTIME_DIR` w spokoju).
- **Opóźnienie "na zegarze aplikacji" (`Task::after`) nie pasuje do pracy w wątku roboczym**: listowanie to `Task::run` na wątku, więc opóźnienie to `thread::sleep` w mocku. Dla aplikacji z wątkami roboczymi to jedyna droga, warto to powiedzieć wprost (i że testy harnessu nie powinny ustawiać opóźnienia globalnie).
- **Stany nietrwałe (ładowanie, postęp kopiowania) trudno pokazać na ekranie bez wyścigu.** Rozwiązanie w mykrut: jawny `Msg::Preview(..)`. Warto opisać ten wzorzec albo dać w `Harness` sposób na wstrzymanie `Task::run` do `release()`.
- Brak: jak zrobić `--screen` w oknie (`--gui`) zamiast bez okna; jak łączyć `cli::Common` z własnymi opcjami (my parsujemy własne przed `common.take`); że `just lint` z `-D warnings` nie obejmuje testów integracyjnych bez `--all-targets`.
- Nieścisłość: sekcja 2 wspomina `cargo upgrade --incompatible allow`, a przykład zakłada `path = "../zelazo/..."`, co w aplikacji spoza repozytorium nie działa (u nas `git` + `branch = "fxes"`).

## imagia

- Brak wygodnego konstruktora `Image` z gotowego bufora RGBA ze stridem; dla zelazo trzeba było dodać `zelazo-scene` tylko dla `Rgba8Image`.
- Brak API "miniatura do rozmiaru w pamięci i na dysku jednym wywołaniem": `generate_or_fail` zapisuje PNG do cache freedesktop, a potem dekoduję go drugi raz do pamięci.
- `imagia::Batch` rozważany dla zadań miniatur i nieużyty: limit zadań w locie w `thumbs.rs` już ogranicza wątki, a `Batch` opóźniałby wyniki pojedynczych elementów. Wygodniej byłoby mieć wariant ze strumieniowym zwracaniem wyników.
- Feature `raw` włączony: +0,7 MB (38,9 do 39,6 MB), +1 minuta kompilacji. Rozmiar release 37-40 MB to głównie wgpu, resvg, wszystkie kodeki imagii i hayro; ani zelazo, ani imagia nie dają łatwej opcji odchudzenia pod menedżer plików (wystarczy kilka formatów).

## Pozostałe zależności (z obejściami)

- **winit / sctk-adwaita (przez zelazo-shell).** Przy każdym starcie na Waylandzie `WARN sctk_adwaita::buttons: Ignoring unknown button type:` (pusty typ przycisku z konfiguracji GNOME), nieszkodliwe, ale szum w logu. Do zgłoszenia: sctk-adwaita (nieznany układ przycisków w `gsettings`), winit (czytelniejszy błąd braku kompozytora).
- **hayro (PDF).** Miniatura pierwszej strony wymaga ręcznego `font_resolver` z czcionkami standardowymi (`FontQuery::Standard`/`Fallback`) i własnego przeliczenia `RenderSettings` na skalę; domyślny resolver (feature) oszczędziłby 15 linii. Wynik (`take_unpremultiplied`) trzeba ręcznie przepisać do bufora RGBA przed przekazaniem do imagii.
- **lofty (okładki audio).** Aby wywołać `tag.pictures()`/`title()` trzeba importować cechy (`TaggedFileExt`, `Accessor`), a kompilator uznaje import za nieużyty; w kodzie został `let _unused: &dyn Accessor = t;`. Prelude (`lofty::prelude::*`) rozwiązałoby problem, o ile istnieje w używanej wersji (do sprawdzenia).
- **md-5 0.11 i `cfg-if`.** Po dodaniu imagii (`cfg-if ^1.0.5`) stary `Cargo.lock` miał `cfg-if 1.0.4` i `cargo build` padał na rozwiązywaniu wersji aż do `cargo update`.
- **zbus 6.6** (UDisks2). API tylko asynchroniczne (brak `blocking` z 5.x), więc każde wywołanie to `block_on` na krótkim runtime tokio; `OwnedValue` przemianowano na `OwnedVariant` (stare aliasy w `zbus::zvariant` są deprecated, ostrzeżenia); `MessageStream` wymaga `futures-lite`/`futures-util` do `.next()` (brak re-eksportu `StreamExt`).
- **trash.** `trash::delete_all` jest blokujące (wołane z wątku roboczego). **opener.** `opener::open` zwraca błąd dopiero po uruchomieniu procesu pomocniczego, więc w mocku jest wyłączone na poziomie aplikacji, nie biblioteki.
- **Narzędzia zewnętrzne** (`gio`, `ffmpegthumbnailer`, `pkexec`) są wołane jako procesy; to dług aplikacji, nie wada bibliotek.
