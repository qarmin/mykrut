# Ocena zelazo i imagia po przepisaniu mykrut

Notatki z przepisywania menedżera plików (mykrut) z Slint na zelazo (git, branch `master`, rewizja d45892fa) z imagia 0.2.0 do całej obsługi obrazów. Wszystko poniżej pochodzi z realnych sytuacji z tej pracy (surowe notatki: `tmp/ZELAZO_NOTES.md`), nie z ogólnych wrażeń. Stan aplikacji w momencie pisania: lista i siatka z miniaturami, zakładki, kopiuj/wytnij/wklej z postępem i konfliktami, kosz, wyszukiwanie, właściwości, ustawienia, zakładki użytkownika, upuszczanie plików z innych aplikacji, 36 testów harnessu, 100 tys. plików w katalogu bez problemu.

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
