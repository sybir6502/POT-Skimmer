# skimmer — wielokanałowy dekoder CW dla SDR (Linux)

[English](README.md)

Dekoduje jednocześnie wszystkie sygnały telegraficzne w wybranym wycinku pasma
(25–200 kHz). Wyświetla waterfall ze znakami wywoławczymi oraz listę kanałów
z odbieranym tekstem. Wykryte stacje publikuje jako spoty, także przez telnet
w formacie DX cluster.

> **Obsługiwany sprzęt:** na razie działa tylko z **HackRF One**. Trwają prace
> nad obsługą kolejnych urządzeń SDR. Do tego czasu inne odbiorniki, które
> potrafią wysyłać próbki IQ na stdout, mogą działać przez `--source stdin`
> (zob. [Inne źródła](#inne-źródła)), ale nie były testowane.

## Wymagania

* Rust (cargo)
* dla HackRF: `sudo apt install hackrf` (program `hackrf_transfer` i reguły udev)

## Budowanie

```sh
cargo build --release
```

## Uruchomienie

GUI z HackRF na 40 m (domyślnie 7020 kHz ±25 kHz):

```sh
target/release/skimmer
target/release/skimmer --freq 14030 --span 100 --lna 24 --vga 30
```

HackRF jest strojony 250 kHz powyżej środka pasma (`--lo-offset`), żeby pik DC
nie wypadał w dekodowanym zakresie. Odbiór HF wymaga anteny podłączonej
bezpośrednio do HackRF (zakres od 1 MHz). Pomaga filtr pasmowy lub
przedwzmacniacz. Wzmocnienia LNA/VGA ustawia się suwakami w oknie.

Tryb terminalowy (bez okna): spoty na stdout, serwer telnet na porcie 7300:

```sh
target/release/skimmer decode --freq 7020 --mycall SP5XYZ
```

Programy logujące (N1MM, Log4OM, CQRLOG…) mogą łączyć się z `localhost:7300`
jak z DX clustrem.

### Inne źródła

```sh
# plik IQ (s8/u8/cs16/cf32), np. nagranie z hackrf_transfer -r plik.iq
skimmer --source file --file plik.iq --input-center 7200 --freq 7020 --realtime --loop

# dowolny program wypisujący IQ na stdout, np. rtl_sdr (u8) — nietestowane
rtl_sdr -f 7200000 -s 2048000 - | skimmer decode --source stdin --format u8 \
        --rate 2048000 --input-center 7200 --freq 7020
```

### Sygnał testowy

Wbudowany generator tworzy nagranie z ośmioma stacjami CW o różnej prędkości
(16–40 WPM) i SNR (8–25 dB), z kluczowaniem ręcznym i QSB:

```sh
skimmer gen --seconds 60 -o test.iq
skimmer --source file --file test.iq --input-center 7200 --freq 7020 --realtime --loop
```

## Jak to działa

1. **DDC** — przesunięcie częstotliwości (NCO) i wielostopniowa decymacja
   filtrami FIR (okno Kaisera, 70 dB) z 2 MS/s do szerokości pasma.
2. **Analiza widma** — FFT z oknem Hanna, binem ~48 Hz i krokiem 1/8 okna
   (~2,6 ms). Szum jest szacowany jako 30. percentyl średniej mocy w okolicy
   ±2 kHz.
3. **Detekcja** — kanał powstaje, gdy bin często przekracza szum o 8 dB, jest
   lokalnym maksimum i nie jest listkiem bocznym silniejszego sygnału. Znika po
   30 s ciszy.
4. **Dekoder (osobny w każdym kanale)**
   * koherentny filtr dopasowany: zespolone wyjście binu, kompensacja
     resztkowej odchyłki częstotliwości, uśrednianie na ½ kropki (pasmo
     zwęża się dla wolniejszych stacji);
   * poziom sygnału jako 80. percentyl obwiedni z 2,5 s plus szybki detektor
     szczytowy; próg w połowie (dB) między szumem a sygnałem, z histerezą;
   * prędkość z klasteryzacji (2-means) długości elementów, z korektą
     przesunięcia progu (różnica średniej kropki i przerwy);
   * odrzucanie zakłóceń: krótkie impulsy, krótkie przerwy, nośne,
     pojedyncze „E/I/T” w przerwach.
5. **Spoty** — znak jest zgłaszany po co najmniej 2 wystąpieniach w kontekście
   CQ/DE/TEST (albo 3 bez kontekstu). Warianty różniące się jednym znakiem od
   częstszego znaku są odrzucane. Ten sam znak jest zgłaszany ponownie po
   10 minutach.

## Język

Domyślnie komunikaty, GUI i `--help` są po angielsku. Inny język wybiera się
parametrem (w dowolnym miejscu linii poleceń, wielkość liter bez znaczenia):

```sh
skimmer lang=PL
skimmer --lang pl decode
SKIMMER_LANG=pl skimmer --help
```

Dostępne: `en`, `pl`, `it` (włoski), `de` (niemiecki), `es` (hiszpański),
`uk` (ukraiński, także `ua`), `hr` (chorwacki). W GUI język można też zmienić
listą w prawym górnym rogu.

## Diagnostyka

* `SKIMMER_TRACE=7040.0 skimmer decode ...` — wypisuje czasy elementów kanału
  o danej częstotliwości (kHz).
* `SKIMMER_SCREENSHOT=plik.png:20 skimmer ...` — po 20 s zapisuje zrzut okna
  i kończy działanie.

## Licencja

MIT, zob. [LICENSE](LICENSE).
