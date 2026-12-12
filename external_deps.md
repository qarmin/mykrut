# Zewnętrzne zależności: uwagi z przepisywania mykrut

Ten plik zbiera obserwacje o zależnościach, na które autor ma wpływ (przede wszystkim **zelazo** i **imagia**, najdokładniej opisane), oraz krótko o pozostałych, gdzie poprawka wymaga długiej drogi przez cudzy projekt i często nie dojdzie do skutku; przy nich podaję obejścia, bo to one się liczą. Sekcje: zelazo i imagia (poniżej), potem "Aktualizacja: ręczne zaznaczanie i hover", na końcu "Pozostałe zależności".

Notatki z przepisywania menedżera plików (mykrut) z Slint na zelazo (git, branch `master`, rewizja d45892fa) z imagia 0.2.0 do całej obsługi obrazów. Wszystko poniżej pochodzi z realnych sytuacji z tej pracy (surowe notatki: `tmp/ZELAZO_NOTES.md`), nie z ogólnych wrażeń. Stan aplikacji w momencie pisania: lista i siatka z miniaturami, zakładki, kopiuj/wytnij/wklej z postępem i konfliktami, kosz, wyszukiwanie, właściwości, ustawienia, zakładki użytkownika, upuszczanie plików z innych aplikacji, 81 testów aplikacji i 39 testów rdzenia, 100 tys. plików w katalogu bez problemu.

## Krótko

Zelazo jest zaskakująco dojrzałe jak na wersję 0.1 bez wydania: model Elm (stan, `Msg`, `update`, `view`) jest spójny, wydajność wirtualizowanej listy jest świetna, a zestaw do testowania (`zelazo-test::Harness`) to najlepsza rzecz, jaką widziałem w jakimkolwiek Rustowym GUI. Największe braki dotyczą widgetów "dla aplikacji z prawdziwymi danymi": nie ma przycisku z ikoną, zamykalnych zakładek, tabeli z ikonami/wielokrotnym zaznaczaniem, kontroli nad wyrównaniem tekstu w przycisku, zdarzenia "zmienił się widoczny zakres" i modyfikatora Alt. Większość tego da się obejść w aplikacji, ale obejścia są hackami po `map_node`.

## Co jest dobre

- **Harness i diagnostyki.** `Harness::new(app).size(900, 600).listen(&inbox).assets(..)`, potem `click("klucz")`, `press_key`, `drop_files`, `scroll`, `rect`, `settle`, `advance`, `save_png`. Całe scenariusze (kopiowanie z konfliktem i anulowaniem, wyszukiwanie z debounce, ładowanie miniatur w tle, zakładki) testują się w milisekundach i deterministycznie. Każda klatka w testach jest walidowana: duplikat klucza (`grid-row-0` kolidujący z kluczem slotu `virtual_list`) wywalił test z pełną ścieżką węzła i podpowiedzią. To oszczędziło mi godzin.
- **Pętla screenshotów.** `save_png` + narzędzie Read do oglądania PNG: zmiana UI -> test -> obraz w ok. sekundę. Tak poprawiłem wyrównanie nagłówków, podświetlenie zaznaczenia, wygląd zakładek i dialogu ustawień bez uruchamiania okna.
- **`Inbox<Msg>` + `Runtime::listen`.** `Task::run` daje dokładnie jedną wiadomość, ale `Inbox` pozwala wątkowi roboczemu wysyłać dowolnie wiele (postęp kopiowania, partie wyników wyszukiwania, liczniki rozmiaru katalogu) i budzi okno. Do tego wystarczyło sklonować `Inbox` z aplikacji przed oddaniem jej do `run_app`.
- **`virtual_list` i klatka.** 100 000 wierszy: pierwsza klatka 6 ms, klatka po przewinięciu 2,8 ms, krok klawiatury + klatka 2,6 ms (release, harness z rasteryzacją CPU). Zelazo nigdy nie było wąskim gardłem; wszystkie moje problemy z wydajnością były w kodzie modelu (O(n) status, klonowanie wektora wpisów, sortowanie jednowątkowe). `h.stats()` z liczbą węzłów i kosztem klatki bardzo pomaga to zobaczyć.
- **Ikony SVG.** `SvgAssets::add_lazily` + `SvgSource::new(name, w, h)` (z `.colors()` dla kolorowych) dają ostre ikony w dokładnym rozmiarze, a monochromatyczne ładnie zmieniają kolor z motywem. 40 SVG-ów, zero kosztu startu.
- **`SharedAssets` na miniatury.** `replace(name, Rgba8Image)` z dowolnego wątku zwraca źródło, które widok rysuje przez `Element::image`; `remove` pozwala zrobić budżet pamięci. Proste i działa.
- **Dokumentacja.** `docs/GUIDE.md`, `APP_STRUCTURE.md`, `WORKFLOW.md` i komentarze w kodzie są konkretne, pisane z pamięcią o pułapkach (np. dlaczego źródło obrazu ma sufiks `#2`). Czytanie źródeł widgetów (`virtual_list.rs`, `dialog.rs`, `tabs.rs`) było najszybszą drogą do odpowiedzi i kod jest czytelny.
- **Zdarzenia na poziomie elementu.** `on_files` (upuszczanie plików z innych aplikacji), `on_scroll`, `on_context_menu`, `on_pointer_down` z modyfikatorami i licznikiem kliknięć: wszystko, czego potrzebuje menedżer plików do zaznaczania z Ctrl/Shift i dwukliku, jest. `Task::timer(nazwa, ..)` zastępujące poprzedni timer o tej samej nazwie to gotowy debounce.

## Co jest złe lub brakuje

1. **Przycisk z ikoną / ikoną i tekstem.** `button(cx, key, label)` przyjmuje tylko tekst. Pasek narzędzi, panel boczny, zakładki i dialogi chcą ikon. Obejście: `button().build().map_node(|n| { n.children.clear(); ...})` i `.child(ikona)`: działa, ale to grzebanie w węźle IR, a nie API. Dotyka też dostępności (nazwa przycisku zostaje z etykiety, co akurat jest dobre).
2. **Wyrównanie etykiety w przycisku.** Etykieta zawsze jest wyśrodkowana; `justify: Start` na węźle przycisku nic nie zmienia, bo tekst zajmuje całą szerokość i centruje się sam. Nagłówki kolumn i elementy panelu bocznego musiałem budować ręcznie jako `Role::Button`.
3. **`tabs` nie nadaje się do zakładek przeglądarkowych.** Widget owija zawartość w panel z paddingiem i nie ma przycisku zamykania ani ikon. Napisałem własny pasek (`Role::Tab` + `.on_press`) z zamykaniem; to ok. 40 linii, ale zwykły `tabs` powinien umieć "tylko pasek" i element zamykający.
4. **Brak tabeli użytecznej dla menedżera plików.** Jest `table`, ale nie ma ikon w komórkach, zaznaczania wielu wierszy, wirtualizacji z własnymi wierszami ani kolumn o zmiennej szerokości z prawdziwego zdarzenia. Zbudowałem `virtual_list` + ręczny nagłówek i musiałem ręcznie wyrównać padding (wiersz ma padding + 1 px ramki listy: nagłówek rozjechał się o 9 px, dopóki tego nie zauważyłem na screenshocie).
5. **Brak zdarzenia "zmienił się widoczny zakres" z `virtual_list`.** Żeby ładować miniatury tylko dla widocznych elementów, widok zapisuje geometrię do `Arc<Mutex<..>>` (efekt uboczny w `view`, brzydko), a `on_scroll` wysyła wiadomość, która ten stan odczytuje. Zmiana rozmiaru okna bez przewijania nie odświeża zakresu. Czystym rozwiązaniem byłby `VirtualList::on_visible(|range| Msg)`.
6. **Brak siatki wirtualizowanej.** Siatkę miniatur zrobiłem jako `virtual_list` wierszy po N komórek, gdzie N liczę z `cx.viewport("grid").width`; skróty klawiszowe (lewo/prawo/góra/dół) i `scroll_to` trzeba przeliczać ręcznie. `grid` w widgetach jest tylko układem.
7. **Brak modyfikatora Alt (i Meta).** `Modifiers` ma tylko `shift` i `ctrl`: Alt+Left/Right (wstecz/dalej), Alt+Enter (właściwości), Alt+litera są niemożliwe. `Key::Char('+')` dla Ctrl+plus wymaga ręcznego dopasowania także `'='`.
8. **Wybór zaznaczenia w motywie ciemnym.** Wiersz z `selected: true` i wypełnieniem `SURFACE` jest rysowany kolorem `surface-selected`, który w ciemnym motywie jest prawie niewidoczny; musiałem jawnie dać `color::SELECTION`. Domyślny wygląd zaznaczonego `ListItem` powinien być czytelny.
9. **Tekst w siatce.** Jest `text_align` i `text_overflow(Ellipsis)`, ale brak przycinania do N linii; nazwy plików w siatce są jednowierszowe z wielokropkiem (w starej aplikacji były dwuliniowe).
10. **Radio w poziomie zawija etykiety.** `radio_group(..).horizontal()` w dialogu 340 px zawijało "128 px" do dwóch linii; dialog ma stałą szerokość `DIALOG_WIDTH`, której nie da się zmienić z zewnątrz (karta jest wewnątrz widgetu, aplikacja dostaje tylko backdrop). Przydałaby się opcja szerokości dialogu.
11. **Zależności git.** Jeden framework to u mnie siedem wpisów (`zelazo-app`, `-ir`, `-shell`, `-theme`, `-widgets`, `-test`, `-protocol`) plus trzy, które musiałem dodać, żeby sięgnąć po `SharedAssets` (`zelazo-raster-cpu`), `SvgAssets` (`zelazo-svg`) i `Rgba8Image` (`zelazo-scene`): żadne nie jest re-eksportowane z crate'ów, których używa się na co dzień. Potrzebny jest crate-parasol `zelazo` z feature'ami albo przynajmniej `zelazo_app::assets::{SharedAssets, SvgAssets, Rgba8Image}`.
12. **`Task::run` zwraca jedną wiadomość.** Dla postępu i strumieni trzeba `Inbox`, który musi powstać przed `run_app`, a w `run_app` podpina się go przez `harness.runtime_mut().listen(..)` w domknięciu `prepare`. Działa, ale nie jest oczywiste z dokumentacji (znalazłem w `Inbox` i `Harness::listen`). Wygodniejsze byłoby `Task::stream(|sender| ..)`.
13. **Brak natywnego okna wyboru plików, schowka plików i drag-and-drop wychodzącego.** `Task::copy_to_clipboard` to tylko tekst (kopiuję `file://` URI jako tekst, więc nie wkleję plików do innego menedżera). Brak źródła przeciągania na zewnątrz (jest tylko przyjmowanie `on_files`).
14. **Kolejność dzieci i warunkowe elementy.** Nie ma `insert_child`, więc warunkowy pasek (wyszukiwanie) wymusił przebudowę drzewa roota z listy; `with_children(Option<Element>)` działa, bo `Option` jest `IntoIterator`, ale trzeba na to wpaść.
15. **Rozmiar buildów.** Pierwszy build drzewa zależności w release trwa ok. 2 minuty na 24 rdzeniach, dev (zależności na O3) rebuild aplikacji ok. 10 s. Test release blokuje katalog `target`, więc w tym czasie nie zbuduję niczego innego (to cecha cargo, ale przy tak długich buildach boli). Rozmiar binarki release (`opt-level=3`, thin LTO, strip): 37 MB; to dużo, głównie wgpu, resvg, imagia (wszystkie kodeki) i hayro; zelazo samo nie daje opcji wyłączenia GPU/CPU rendererów, żeby go zmniejszyć. Pełny `cargo build --release` po zmianie aplikacji: ok. 1 minuta.

## Błędy znalezione (i obejścia)

- **Etykieta przycisku nie daje się wyrównać do lewej** (patrz 2). Minimalnie: `button(cx, "k", "tekst").ghost().build().map_node(|mut n| { n.layout.justify = Justify::Start; n })` nic nie zmienia. Obejście: własny `Element::new(key, Role::Button)` z dzieckiem tekstowym.
- **Kolizja kluczy ze slotami `virtual_list`.** Slot ma klucz `{key}-row-{i}`; moje wiersze `grid-row-{i}` w liście o kluczu `grid` dały `DuplicateKey`. To nie błąd zelazo, ale konwencję warto udokumentować przy `virtual_list` (zawsze unikać `-row-` w kluczach potomnych).
- **Timery w harnessie.** `Task::timer`/`after` nie odpalają się w `settle()`; trzeba `h.advance(ms)`. Test wyszukiwania wisiał, dopóki nie dodałem `advance` w pętli oczekiwania. Warto dopisać do GUIDE przy opisie `settle`.
- **Stan współdzielony między testami.** Nie błąd zelazo, ale pułapka: `settings::load()` czytał prawdziwy plik użytkownika i testy (`ShowHidden(true)`) go zapisywały. Naprawione przez ustawienie `XDG_CONFIG_HOME` na katalog tymczasowy w testach.

## Ergonomia API

Elm-owy podział działa dobrze, a `Element` jako builder (`Element::new(key, Role).layout(..).style(..).child(..).on_press(..)`) jest czytelny. Mocne strony: klucze są obowiązkowe i stabilne (to one pozwalają testom i agentom adresować węzły), `Role` wymusza sensowną dostępność, `LayoutStyle` jest bliski flexboxowi, więc nie trzeba się uczyć nowego modelu. Słabsze strony: struktury układu (`LayoutStyle`, `Edges`, `Size<Dimension>`) są gadatliwe; do prostego "rozciągnij i przytnij" potrzebny był własny helper `fill()` (grow=1, basis=0, min_size=0). Brakuje skrótów w stylu `.grow()`, `.width(px)`, `.padding(x)` na `Element`. Wygodne byłoby też `Element::text(..).ellipsis()`.

## Wydajność w czasie działania

Zob. `docs/PERFORMANCE.md`. Katalog ze 100 000 plików: lista 55 ms (po poprawce mojego kodu), pierwsza klatka 6 ms, klatka przewijania 2,8 ms, siatka 4 ms, RSS +48 MB. Zelazo nie kosztuje nic, co by się liczyło; koszt był w moim modelu. Wady: nie sprawdziłem GPU (harness rasteryzuje na CPU), a F12 daje nakładkę ze statystykami w prawdziwym oknie.

## imagia (krótko)

- API: `thumbnail_file(path, w, h)` + `Image::into_rgba8()` to dokładnie to, czego potrzebuje GUI; `Decode::threads` i `Batch` dają kontrolę nad wątkami, `catch-panics` zamienia panikę kodeka na błąd. EXIF przez `read_exif` zastąpił `kamadak-exif` bez straty pól.
- Szybkość: 12-megapikselowy JPEG -> miniatura 128 px w ok. 7 ms (144/s na jednym wątku, 562/s na 4, 1588/s na 24 rdzeniach), dzięki skalowaniu w domenie DCT. Trafienie w cache freedesktop: 21 us/plik. To szybsze niż mogłem oczekiwać; zbędne było nawet ograniczanie liczby jednoczesnych zadań.
- Braki/niedogodności: brak wygodnego konstruktora `Image` z gotowego bufora RGBA ze stridem; dla zelazo trzeba było dodać `zelazo-scene` tylko dla `Rgba8Image`; brak dedykowanego API "miniatura do rozmiaru w pamięci i na dysku jednym wywołaniem" (u mnie: `generate_or_fail` zapisuje PNG do cache, a potem dekoduję go drugi raz). Obsługa RAW/HEIC nie została jeszcze włączona (feature `raw`), więc nie oceniam kosztu kompilacji.

## Aktualizacja: widok dwupanelowy, eksplorator, okno i czcionki

Druga część pracy (podział na dwa panele, "otwórz za pomocą", urządzenia, obserwator katalogów, CLI) dołożyła kilka konkretnych obserwacji:

- **Eksplorator (`Harness::explore`) znalazł prawdziwego buga w minutę.** Moje korzeniowe `on_shortcut` zwracało `Some(Msg)` dla każdego klawisza, więc Tab nigdy nie przesuwał fokusu (`KeyboardTrap` na każdej kontrolce). Żaden z moich ręcznych testów tego nie wykrył. Kolejne ziarna (do 38) znalazły siatkę z elementem 256 px szerszym od wąskiego panelu (`ContentOverflows`). Uwaga praktyczna: eksplorator naciska Delete/Backspace na sfokusowanych węzłach, więc aplikacja pracująca na prawdziwych plikach potrzebuje "więzienia" (u mnie `cfg(test)` w `Tab::navigate` odrzuca ścieżki poza katalogiem testowym); `Element::destructive` nie obejmuje skrótów na korzeniu. Warto w dokumentacji eksploratora opisać ten wzorzec.
- **Tekst zawija się domyślnie**, także w komórce wiersza o stałej wysokości: nazwa pliku z 200 znaków zrobiła komórkę 120 px w wierszu 28 px, a nazwa ze znakiem nowej linii łamała się na dwie linie. Każdą jednoliniową komórkę trzeba jawnie oznaczyć `text_overflow(Ellipsis)` (diagnostyka `ContentOverflows` to wychwyciła, za co jej dziękuję). Rozsądniejszy byłby domyślny `Clip`/`Ellipsis` dla `Element::text` w kontenerze o stałej wysokości albo ostrzeżenie z podpowiedzią.
- **Wbudowane czcionki nie mają CJK ani emoji.** Test z nazwą `日本語.txt` i emoji daje `MissingGlyph` i kwadraciki; w prawdziwym oknie zelazo skanuje czcionki systemowe leniwie (dobre rozwiązanie), ale działa to tylko, gdy użytkownik ma takie czcionki. Dla menedżera plików, który pokazuje dowolne nazwy, brak glifów jest widoczny od razu; przydałby się jawny fallback (fontconfig) albo mały pakiet Noto jako opcjonalny feature. W harnessie trzeba pamiętać o `system_fonts_when_missing()`.
- **`split_view` działa dobrze** (przeciąganie i klawiatura), a `cx.size(klucz)` z poprzedniej klatki wystarcza do przeliczania proporcji. Brakuje minimalnego rozmiaru wynikającego z zawartości: zbyt wąski panel daje diagnostyki przepełnienia, więc `MIN_PANE` dobrałem ręcznie i dołożyłem `Overflow::Clip` w wierszach.
- **Klucze są globalne w oknie.** Dwa panele z tą samą listą wymusiły prefiksy `t{n}-` w każdym kluczu wiersza i komórki oraz osobny klucz `virtual_list` na panel. To rozsądna cena za adresowalność w testach, ale `Element::scope(prefiks)` (automatyczne prefiksowanie potomków) bardzo by pomogło.
- **Brak źródła przeciągania i brak zmiany tytułu okna.** Przeciąganie wewnętrzne między panelami jest niemożliwe bez wsparcia frameworka (jest tylko `on_files` z zewnątrz, `slide`, `pan`); nie ma też `Task::set_title`, więc tytuł okna nie pokaże bieżącej ścieżki. Kółko myszy z Ctrl (zoom siatki) też nie ma zdarzenia.
- **CLI z `zelazo_shell::cli::Common` to prezent**: `--png`, `--tree`, `--stats`, `--stdio`, `--mcp`, `--control` dostałem w ok. 80 liniach (`app/src/cli.rs`), razem z trybem serwera dla agentów. Pułapka: `tracing_subscriber::fmt` domyślnie pisze na stdout, co psuje protokół JSON-RPC na stdout; trzeba `with_writer(stderr)` (warto dopisać do GUIDE).
- **Testy z czasem rzeczywistym.** Obserwator plików (`notify`) wysyła zdarzenia z własnego wątku; harness `settle()` nie czeka na nie, więc test musi pętlić `settle` + `advance` do warunku z limitem czasu. Dobrze byłoby mieć `Harness::wait_until(|app| ..., timeout)` zamiast własnej pętli w każdym teście.

## Priorytetowa lista życzeń dla autora zelazo

1. Przycisk z ikoną (i ikoną + tekstem) oraz możliwość wyrównania etykiety (`Button::icon`, `Button::align`).
2. Zdarzenie zakresu widocznych elementów z `virtual_list` (`on_visible`) oraz wirtualizowana siatka (`virtual_grid`) z `scroll_to` po indeksie.
3. Modyfikator Alt/Meta w `Modifiers` oraz `Key::Char` znormalizowany dla klawiszy z shiftem.
4. Crate-parasol `zelazo` z re-eksportem `SharedAssets`, `SvgAssets`, `Rgba8Image`, motywów i `Harness`.
5. `Task::stream` / łatwiejszy `Inbox` w `run_app` (np. `run_app(app, options).with_inbox(&inbox)`).
6. `tabs` w wariancie "sam pasek" z zamykaniem; `table` z ikonami w komórkach, zaznaczaniem wielu wierszy i zmianą szerokości kolumn.
7. Czytelniejsze domyślne podświetlenie zaznaczenia w ciemnym motywie; opcja szerokości `dialog`.
8. Schowek plików (`text/uri-list`, `x-special/gnome-copied-files`) i wychodzący drag-and-drop.
9. Skróty do układu (`.grow()`, `.fill()`, `.width(px)`, `.padding(..)`) i `Element::text(..).ellipsis()`; przycinanie do N linii.
10. W GUIDE: opis `advance` w testach z timerami, konwencja kluczy potomnych `virtual_list`.

## Aktualizacja: zaznaczanie gumką i hover pustego miejsca

Dwie konkretne sprawy z użycia aplikacji (zgłoszone przez użytkownika), obie ujawniły luki w zelazo:

- **Węzeł, który słucha zdarzeń, zawsze dostaje wariant `-hover` swojego wypełnienia, bez możliwości wyłączenia.** Lista siatki ma `on_scroll` (potrzebny do ładowania miniatur), a jej wypełnienie to `color::SURFACE`, więc cały pusty obszar listy jaśniał pod wskaźnikiem (`surface-hover`); w widoku listy nic takiego się nie działo, bo tam lista nie słucha. Odkryłem to dopiero porównując piksele zrzutów przed i po `Harness::hover` (żadna diagnostyka tego nie widzi). Obejście: wypełnienie i ramka z tokenów bez wariantu hover (`color::BACKGROUND`), kosztem innego wyglądu. Propozycja: `Style::no_hover()` / `.hoverable(false)` albo hover tylko dla węzłów z `on_press`/`on_pointer_down`, nie dla każdego słuchacza (scroll nie jest interakcją, która ma coś podświetlać).
- **`on_scroll` wolno wiązać tylko z węzłami o roli, która produkuje Scroll** (lista, nie `Group`): walidator ostrzega `EventNotSupportedByRole`, co w testach jest błędem. To dobre, ale komunikat nie mówi, które role są dopuszczalne (`role_accepts` jest w API, warto go przywołać w podpowiedzi).
- **Zaznaczanie gumką jest do zrobienia, choć nie wprost.** Węzeł wciśnięty dostaje `Drag` ze współrzędnymi lokalnymi `x, y` i krokiem `dx, dy`; z samego `Drag` da się złożyć prostokąt, jeśli aplikacja zna pozycję wciśniętego węzła w treści listy (wiersz: `indeks * wysokość`; tło: przesunięcie przewinięcia i listy w panelu z `cx.scroll`/`cx.size`). Pierwszy `Drag` ma `dx, dy` względem poprzedniej pozycji wskaźnika, więc punkt startu wychodzi jako `(x - dx, y - dy)`; w harnessie `press_down(Selector::Point)` nie ustawia poprzedniej pozycji, więc test musi poruszyć wskaźnik przed wciśnięciem, albo przyjąć start = pierwszy punkt. Brakuje: `Drag` bez modyfikatorów (Ctrl przy gumce trzeba zapamiętać z `on_pointer_down`), zdarzenia końca przeciągania z pozycją (jest tylko `on_drop` dla celu) i gotowego widgetu `selection_band`. Potrzebne byłoby `on_drag_start`/`on_drag_end`.
- **Eksplorator znalazł kolejny błąd po dodaniu obsługi `Drag`**: przeciągnięcie uchwytu kolumny do minimalnej szerokości wypychało etykietę nagłówka poza pudełko (`W-LAYOUT-003`). `Role::Button` z tekstem nie przycina ani nie skraca etykiety domyślnie; trzeba było dodać `overflow_x: Clip` i `TextOverflow::Ellipsis` ręcznie w dwóch miejscach. Domyślna etykieta przycisku powinna się skracać (`Ellipsis`), gdy brakuje miejsca.
- **Test "nic się nie zmienia" jest tani i skuteczny**: `h.frame()` przed i po `hover` i `assert_eq!` (ramki są porównywalne) wyłapuje każdy niezamierzony efekt hover. Warto mieć to w `zelazo-test` jako `assert_no_visual_change(|h| h.hover(..))`.
- **Wayland a środowisko procesu.** Tryb mock zmieniał `XDG_RUNTIME_DIR` i okno przestawało się otwierać; komunikat winita ("os error at .../wayland/event_loop/mod.rs:89: Could not find wayland compositor") nie wspomina, że szuka gniazda w `XDG_RUNTIME_DIR`/`WAYLAND_DISPLAY`. Do odtworzenia wystarczył `weston --backend=headless --socket=wl-test`, co warto opisać w dokumentacji zelazo przy testach okna (obecnie jest tylko Xvfb).

## Stan po przejściu na gałąź `fxes` (żywa lista: poprawione i nadal otwarte)

Zależność wskazuje teraz `branch = "fxes"` (jeden wpis `zelazo` z funkcjami `wgpu cpu clipboard x11 wayland wayland-csd system-fonts svg protocol test`; bez `glow`, `live`, `jpeg`, `tiff`, bo miniatury idą przez imagia). Aplikacja zbudowana, `cargo clippy --all-targets` czysto, 98 testów aplikacji + 1 mock + 39 rdzenia zielone.

Poprawione na fxes (sprawdzone testem w aplikacji):

- **Hover węzłów tylko od kółka**: usunięte obejście z `BACKGROUND` w siatce; pusty obszar siatki ma znów `SURFACE`, a test `the_empty_area_of_the_grid_does_not_light_up_under_the_pointer` (teraz przez `assert_no_visual_change`) przechodzi bez obejścia.
- **`Harness::wait_until` i `assert_no_visual_change`**: trzy własne pętle z `settle`/`advance`/`sleep` i dwa lokalne helpery zastąpione jednym `tests::wait_for` (20 s limitu); zniknęło 7 ręcznych pętli z `Instant::now()`.
- **`Modifiers::alt` / `meta`**: działają `Alt+Lewo/Prawo` (wstecz/dalej), `Alt+Góra` (wyżej), `Alt+Home`, `Alt+Enter` (właściwości); test `alt_shortcuts_navigate_like_a_browser` naciska je przez `press_key`. Znak z Alt nie trafia już do wyszukiwania "po pierwszej literze".
- **`Button::align(TextAlign::Start)` + `with_icon`**: wpis paska bocznego to teraz zwykły `button(..).align(Start).with_icon(..)` zamiast ręcznie budowanego `Role::Button`.
- **`dialog_with_width`**: używane we właściwościach (460 px); zrzut sprawdzony wzrokowo.
- **Crate-parasol `zelazo` z funkcjami**: zamiast 10 wpisów `zelazo-*`; importy `zelazo::app`, `zelazo::ir`, `zelazo::widgets`, `zelazo::raster`... Wygodne, jedna zmiana w Cargo.toml i sed w źródłach.

Nadal otwarte (zostają obejścia):

- **Przycisk tylko z ikoną** nie istnieje: `Button::with_icon` zawsze dodaje etykietę (i odstęp), więc przyciski paska narzędzi i zamknięcia zakładki dalej czyszczą dzieci przez `map_node` i wstawiają glif. Propozycja: `button(..).icon_only(icon)` z nazwą (tooltip) jako dostępną nazwą.
- Nagłówki kolumn listy (sortowanie ze strzałką, uchwyt zmiany szerokości) i zamykalne zakładki nadal są własnymi `Role::Button`/`Role::Tab`.
- Wszystko z listy życzeń wyżej, czego ta sekcja nie wymienia jako poprawione: `on_visible`/`virtual_grid`, `Task::stream`, schowek plików i drag-and-drop na zewnątrz, Ctrl+kółko, rozmiar okna.

## docs/BEST_PRACTICES.md: ocena przydatności (gałąź fxes)

Bardzo przydatny jako lista kontrolna; zastosowane w mykrut: reguły dla agentów w `CLAUDE.md`, receptury `just run-mock` / `shot` / `shots` / `lint`, rejestr ekranów z `--screen ID` (`app/src/screens.rs`, 22 stany, test sprawdzający diagnostyki i nienazwane klikalne węzły, `Harness::explore` i `sweep_poses` po rejestrze), opcje mocka `--latency` i `--fail-rate`, logi na stderr.

Czego brakuje lub co jest nieprecyzyjne:

- **Wzorzec "mock za cechą (trait)" zakłada aplikację z usługami zwracającymi `Snapshot`.** Menedżer plików ma dysk jako usługę, ale mock "w pamięci" oznaczałby własny VFS; sensowniejsza jest tymczasowa piaskownica na prawdziwym systemie plików z przekierowanym HOME/XDG (zrobione). Warto dopisać ten wariant jako uczciwą alternatywę wraz z wymaganym zabezpieczeniem (odmowa nawigacji poza piaskownicę, test binarny sprawdzający, że prawdziwy HOME nie został ruszony).
- **Opóźnienie "na zegarze aplikacji" (`Task::after`) nie pasuje do pracy w wątku roboczym**: listowanie katalogu to `Task::run` na wątku, więc opóźnienie to `thread::sleep` w mocku. Dokument mówi, że to dopuszczalne tylko dla mocka obsługiwanego oknu; dla aplikacji z wątkami roboczymi jest to jedyna droga, więc warto to powiedzieć wprost (i że testy harnessu nie powinny wtedy ustawiać opóźnienia globalnie).
- **Stany nietrwałe (ładowanie, postęp kopiowania) trudno pokazać na ekranie bez wyścigu.** Rozwiązanie w mykrut: jawny `Msg::Preview(..)`, który ustawia stan bezpośrednio. Warto opisać ten wzorzec w BEST_PRACTICES (albo dać w `Harness` sposób na wstrzymanie `Task::run` do `release()`), bo bez niego każdy rejestr ekranów wymyśla własny.
- **`sweep_poses` z pozą `Pressed` zmienia stan aplikacji** (po sweepie z domyślnymi pozami zniknął węzeł `breadcrumbs`, następne `rect` kończyło się `NoSuchNode`): poza wciśnięcia chyba kończy się zwolnieniem i `on_press` się wykonuje. Dokumentacja mówi "taking each pose back", ale nawigacja po naciśnięciu ścieżki nie jest cofana; w mykrut sweep robimy tylko dla `Hovered` i `Focused`.
- Brak w dokumencie: jak zrobić `--screen` w oknie (`--gui`) zamiast bez okna; jak łączyć `cli::Common` z własnymi opcjami (my parsujemy własne przed `common.take`); że `just lint` z `-D warnings` nie obejmuje testów integracyjnych, jeśli nie ma `--all-targets`.
- Mała nieścisłość: sekcja 2 wspomina `cargo upgrade --incompatible allow`, a przykład Cargo.toml zakłada `path = "../zelazo/..."`, co w aplikacji spoza repozytorium zelazo nie działa (u nas `git` + `branch = "fxes"`).

Nowe obserwacje z tej iteracji:

- `ICU4X data error: No segmentation model for complex script: Chinese/Japanese` jest drukowane na stdout/stderr przy każdym renderze nazwy pliku z japońskimi znakami (a znaki te i tak rysują się jako puste prostokąty, bo w środowisku bez czcionek CJK nie ma fallbacku); komunikat powinien iść przez `log`, nie `eprintln!`, i najwyżej raz na proces.
- Znaczniki czasu `tracing` w logach są w UTC (to nasz subscriber bez strefy; zelazo nie dotyczy).

## Pozostałe zależności (krótko)

Doświadczenie z nimi jest wąskie, więc to tylko to, co faktycznie bolało.

- **winit / sctk-adwaita (przez zelazo-shell).** Przy każdym starcie na Waylandzie w logu pojawia się `WARN sctk_adwaita::buttons: Ignoring unknown button type:` (pusty typ przycisku z konfiguracji GNOME); nieszkodliwe, ale szum w logu. Komunikat błędu braku kompozytora jest słaby (patrz wyżej). Do zgłoszenia upstream: sctk-adwaita (nieznany układ przycisków w `gsettings`), winit (czytelniejszy błąd).
- **hayro (PDF).** Miniatura pierwszej strony wymaga ręcznego podania `font_resolver` z czcionkami standardowymi (`FontQuery::Standard`/`Fallback`) i własnego przeliczenia `RenderSettings` na skalę; sensowny domyślny resolver w crate (feature) oszczędziłby 15 linii i łatwego do pominięcia kroku. Wynik (`take_unpremultiplied`) trzeba ręcznie przepisać do bufora RGBA, zanim trafi do imagii.
- **lofty (okładki audio).** Aby wywołać `tag.pictures()`/`title()` trzeba importować cechy (`TaggedFileExt`, `Accessor`), a kompilator uznaje import za nieużyty, jeśli nie użyje się go jawnie; w kodzie został przez to brzydki `let _unused: &dyn Accessor = t;`. Prelude (`lofty::prelude::*`) rozwiązałoby problem, o ile istnieje w używanej wersji (do sprawdzenia).
- **md-5 0.11 i `cfg-if`.** Po dodaniu imagii (`cfg-if ^1.0.5`) stary `Cargo.lock` miał `cfg-if 1.0.4` przyciągnięty przez md-5 i `cargo build` kończył się błędem rozwiązywania wersji aż do `cargo update`. Zwykła higiena lockfile, ale przy dodawaniu zależności z git/crates.io warto od razu uruchomić `cargo update`.
- **trash, opener, mime_guess, infer, lexical-sort, libc, tokio.** Bez uwag: działały zgodnie z oczekiwaniem. `trash::delete_all` jest blokujące (wołam je z wątku roboczego), a `opener::open` zwraca błąd dopiero po uruchomieniu procesu pomocniczego, więc w trybie mock jest wyłączone na poziomie aplikacji, nie biblioteki.
- **Narzędzia zewnętrzne** (`lsblk`, `udisksctl`, `gio`, `ffmpegthumbnailer`) są wołane jako procesy; to dług (patrz TODO: zbus UDisks2), nie wada bibliotek.

- **zbus 6.6** (UDisks2 w mykrut): API tylko asynchroniczne (brak `blocking`, który był w 5.x), więc każde wywołanie to `block_on` na krótkim runtime tokio z wątku zadania; wbudowany runtime zbus (`default-rt`) działa pod dowolnym executorem. Buildery (`Builder::address(..).name(..).serve_at(..)`) są teraz bezbłędne do `build()`, `OwnedValue` zmieniło nazwę na `OwnedVariant` (stare aliasy w `zbus::zvariant` są deprecated, ostrzeżenia). Dobre: `#[interface]` pozwala w 80 liniach postawić fałszywy serwis UDisks2 i przetestować klienta na prywatnym `dbus-daemon --session` bez dotykania prawdziwych urządzeń. `MessageStream` wymaga `futures-lite`/`futures-util` do `.next()` (brak re-eksportu `StreamExt`).

- **zelazo (uzupelnienie).** `cx.size(key)` zwraca None do pierwszej klatki z layoutem (w testach najpierw `h.rect(..)`); `sweep_poses` z Pressed nawiguje po klikalnych elementach, wiec w testach tylko Hovered i Focused; brak protokolu payloadu dla drop-targetu (on_drop trafia do zrodla), wiec wewnetrzne DnD miedzy panelami wymaga wlasnego stanu; schowek tylko tekstowy.

## Wewnetrzny drag and drop (zelazo fxes)

- `on_drag` + `on_drop` na wezle zrodlowym wystarczaja do przeciagania zaznaczonych wierszy na drugi panel lub na folder (mykrut: `Msg::DragEnd`). Test: `Harness::drag(from, to)` dziala dobrze.
- Brakuje: zdarzenia po stronie celu (enter/leave/drop z payloadem), wiec nie ma podswietlenia celu, a pozycje trzeba liczyc z geometrii (`Drop` ma x/y wzgledem wezla zrodlowego); brak ducha przeciaganego elementu; brak zrodla drag poza okno.
- `on_drop` bez `on_drag` na tym samym wezle nigdy nie dostaje zdarzenia (trzeba dodac pusty `on_drag`); dokumentacja `on_drop` o tym nie wspomina.

## E-RENDER-003 w dlugim eksploratorze

- `explorer_many_seeds` (ignorowany) konczy sie na przypadkowym seedzie bledem frameworka `E-RENDER-003 repainting N regions gave M different pixels than a full render` (2-8 pikseli przy y=217, dol zaznaczonego wiersza paska bocznego). Pojedynczy seed uruchomiony osobno przechodzi, wiec zalezy od historii hover/focus (sledzenie uszkodzen). Wystepuje tez na commicie sprzed prac nad drag and drop. Powtorzenie: `EXPLORE_SEED=132 cargo test -p mykrut explorer_many_seeds -- --ignored` przechodzi, pelny przebieg 126..170 nie.
