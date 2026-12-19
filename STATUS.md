# Stan prac i zadania

Plik do synchronizacji pracy między komputerami. Przed rozpoczęciem pracy
przeczytaj go, a po zakończeniu zaktualizuj: co zrobione, co w toku, co dalej.

Ostatnia aktualizacja: 2026-12-19

## Gdzie co jest

| Co | Gdzie |
|---|---|
| Kod programu | to repozytorium (`main`) |
| Skrypt treningu | `train/train_cw.py` (aktualna wersja, z `--chunk-words`, `--join`, `--no-amp`, `--min-snr`, `--init`, `--dilations`) |
| Dane treningowe | poza repo: `skimmer dataset --out dane --count 30000` (seed 1, ok. 1,8 GB) |
| Modele `.cwnn` | poza repo (zob. niżej); do dołączenia do release, gdy będą gotowe |
| Komputer treningowy | Windows 10, GTX 1070 8 GB, 16 GB RAM, venv w `D:\projekty\skimmer` (PyTorch 2.14.1+cu126) |

## Zrobione

### Dekoder neuronowy: przyczyna porażki i poprawka

* Pierwszy trening (`train_cw.py` bez zmian, 30 epok) dał CER walidacyjny
  0,73 i model nieużywalny. Więcej epok, większy model, niższy LR, mniejsze
  batche ani samo filtrowanie po SNR nic nie zmieniały.
* Wykluczone: dane (tekst zgadza się z kluczowaniem w 100% przykładów, cechy
  z kluczowaniem bez przesunięcia), CTC na GPU (zgodne z CPU), BatchNorm.
* **Przyczyna:** za długie przykłady (6–40 s, 20+ znaków). CTC utyka na
  plateau, na którym zgaduje tylko częste słowa („CQ”, „TEST”, „5NN”). Na
  sztucznym Morse'ie z jednym słowem na przykład ta sama sieć uczy się
  bezbłędnie (CER 0,000), a z 2–4 słowami nie uczy się wcale; tak samo BiLSTM.
* **Poprawka:** `--chunk-words 3` tnie przykłady na fragmenty 1–3 słów
  (cięcie w środku przerwy między słowami, wyznaczonej z kluczowania).

### Wyniki modeli (walidacja offline, pełne przykłady)

Procent poprawnych znaków / całych komunikatów:

| SNR | mały, 96 kan. (`model_chunk.cwnn`) | duży, 128 kan., 12 bloków (`model_chunk_big.cwnn`) |
|---|---|---|
| ≥ 15 dB | 97,6% / 71,1% | 96,4% / 57,9% |
| 10–15 dB | 88,3% / 47,3% | 88,1% / 37,5% |
| 5–10 dB | 56,3% / 2,7% | 59,6% / 3,6% |
| < 5 dB | ~5–10% / 0% | ~4–18% / 0% |

### `skimmer bench` (seed 7, 100 przebiegów)

IQ, 1200 stacji. Spot = stacja zgłoszona z poprawnym znakiem; błędne spoty
na 100 stacji:

| | klasyczny | mały model | duży model |
|---|---|---|---|
| zgłoszone / CER (wszystkie) | 43,8% / 49,2% | 44,1% / 42,9% | 47,8% / 41,4% |
| 10–15 dB, zgłoszone / CER | 63,9% / 27,9% | 67,3% / 15,3% | 71,7% / 13,1% |
| 15–20 dB, zgłoszone / CER | 85,6% / 13,7% | 84,7% / 7,5% | 89,8% / 5,7% |
| błędne spoty na 100 stacji | **0,2** | 6,9 | 5,1 |

Audio (600 stacji): klasyczny 43,0% / 53,4%, 0,7 błędnych spotów; mały
41,3% / 50,0%, 8,8; duży 44,7% / 48,8%, 5,0.

W skimmerze duży model wypada lepiej niż mały (odwrotnie niż offline).

**Problem:** sieć nie wstawia spacji w przerwie między powtórzeniami nadania
(1,5–3,5 s w generatorze), np. `PSE K CQ` → `PSE KCQ`. Gdy nadanie kończy się
znakiem, powstają błędne spoty typu `VE5MCQ`. W treningu każdy przykład był
jednym nadaniem, więc długiej przerwy oznaczonej spacją sieć nie widziała.
Poprawka: `--join` (pary nadań z 0,5–3 s szumu między nimi, etykieta ze spacją).

### Hermes Lite 2 (`--source hl2`)

* Moduł `src/hl2.rs`: wykrywanie rozgłoszeniem UDP, protokół 1, tylko odbiór
  (MOX nigdy nie ustawiany, drive 0), wzmocnienie LNA, filtry N2ADR według pasma.
* Sprawdzone z prawdziwym HL2 (gateware 73.2, 192.168.1.21) na 40 m: decode
  i GUI czytają stacje. I/Q z radia jest lustrzane względem pozostałych źródeł,
  dlatego jest sprzęgane (sprawdzone przestrojeniem o 3 kHz: stacje zostają
  na swoich częstotliwościach).
* Niesprawdzone: filtry N2ADR (zgodność bitów OC z Quiskiem), inne pasma,
  Windows, szerokości > 50 kHz.

### Windows

* Program kompiluje się i działa na Windows dla źródeł IQ (commit `0fbf3ab`);
  sprawdzone: testy, `gen`, `decode` z pliku, GUI, `bench`, `--model`.
* Paczka `skimmer-0.1.0-windows-x86_64.zip` (statyczny runtime C) zbudowana
  lokalnie; **nie opublikowana** jako release.
* README opisuje wersję Windows (commit `3718df0`).
* Decyzja: audio z radia i CAT na Windows na razie nie robimy.

### Douczenie z `--join`: `RC_model_join_big.cwnn`

Duży model douczony 20 epok z `--chunk-words 3 --join` (start z
`model_chunk_big`). SHA-256 pliku:
`da55109ffb5e3cc6fe738d543146e7926dc0f303df1dcaecdabcdc0e55844ae8`.

`skimmer bench --seed 7 --runs 100`, zgłoszone / CER / błędne spoty na 100 stacji:

| | klasyczny | duży bez `--join` | **RC_model_join_big** |
|---|---|---|---|
| IQ, wszystkie | 43,8% / 49,2% / 0,2 | 47,8% / 41,4% / 5,1 | **47,9% / 40,9% / 3,3** |
| IQ, 10–15 dB | 63,9% / 27,9% | 71,7% / 13,1% | **75,1% / 12,5%** |
| IQ, 15–20 dB | 85,6% / 13,7% | 89,8% / 5,7% | **92,6% / 4,7%** |
| audio, wszystkie | 43,0% / 53,4% / 0,7 | 44,7% / 48,8% / 5,0 | **45,3% / 48,3% / 3,3** |

Słów sklejonych z `CQ` w odczytach IQ: 39 zamiast 295. Pozostałe błędne spoty
to zwykłe błędy odczytu znaku (np. `K0D`, `C1ERR`), nadal ok. 15× więcej niż
z klasycznego dekodera.

## W toku

* `RC_model_join_big.cwnn` do testu w terenie (Hermes Lite 2, porównanie z RBN).

## Modele: nazwy i obieg

* Modele nie trafiają do repozytorium (`*.cwnn` i `*.checkpoint` są
  w `.gitignore`). Wybrany, gotowy model dołączamy do release.
* Obiecujące modele po treningu dostają prefiks `RC_` w nazwie pliku (np.
  `RC_model_join_big.cwnn`). Pliki `RC_` przenosimy przez Google Drive na
  stanowisko testowe.
* Checkpointy (do wznawiania treningu) przenosimy poza GitHubem.

## Test w terenie: Hermes Lite 2 i RBN

Plan: modele `RC_` uruchomić w innej lokalizacji z Hermes Lite 2 i dobrą
anteną, równolegle z klasycznym dekoderem, i porównać spoty z tym, co
w tym samym czasie i paśmie pokazuje RBN (Reverse Beacon Network).

* Źródło dla HL2 jest gotowe: `--source hl2` (zob. wyżej „Hermes Lite 2”).
  Przed wyjazdem sprawdzić na docelowym paśmie i z płytką filtrów N2ADR.
* Do porównania z RBN: zapisywać spoty z obu dekoderów z czasem
  (klaster DX skimmera, port 7300) i pobrać spoty RBN z tego samego okresu.

## Zadania na przyszłość

1. **Błędne spoty z sieci.** Po `--join` 3,3 na 100 stacji wobec 0,2
   z klasycznego dekodera. Pomysł: wymagać potwierdzenia znaku (np. dwa
   zgodne odczyty albo zgodność z klasycznym dekoderem) przed wysłaniem spotu.
2. **Wybór i publikacja modelu.** Najlepszy model dołączyć do release
   i opisać w README, który plik `.cwnn` pobrać.
3. **Release v0.1.0 na GitHub** z zipem dla Windows (wymaga `gh` albo ręcznie
   przez stronę). Tag na commicie z poprawką dla Windows lub nowszym.
4. **Słabe sygnały (< 5 dB).** Sieć prawie nic nie czyta. Pomysły: więcej
   danych z niskim SNR (`skimmer dataset` z większym `--count`), trening
   z naciskiem na 0–10 dB. Większy model sam nie pomógł.
5. **Lżejszy model RC:** douczyć mały model (`model_chunk`, 96 kanałów)
   z `--join` jako tańszą obliczeniowo wersję `RC_` (ok. 2× mniej CPU niż duży);
   na GTX 1070 ok. 1 h. Odłożone na po teście w terenie.
6. **Opóźnienie sieci:** dekodowanie krokami po ~4 s, tekst pojawia się
   kilka sekund później niż z klasycznego dekodera.
7. **Windows:** sprawdzić `--source rtlsdr` i `--source hackrf` z prawdziwym
   sprzętem. Audio z radia (WASAPI) i CAT (port COM) odłożone.
8. **SDRplay RSP1:** nadal nie odbiera sygnałów na testowanym klonie (zob. README).

## Uwagi praktyczne

* GTX 1070 (Pascal): PyTorch tylko z indeksu `cu126` (nowsze buildy nie
  obsługują sm_61): `pip install "torch==2.14.1+cu126" --index-url https://download.pytorch.org/whl/cu126`.
  Trening z `--no-amp` (fp16 na tej karcie jest wolniejsze) i
  `--batch-frames 600000` (500000 dla `--channels 128`); domyślne 1,5M nie
  mieści się w 8 GB.
* Czas na GTX 1070: mały model 60 epok z `--chunk-words` ok. 70 min, duży
  ok. 100 min.
* `skimmer bench` na Windows: 100 przebiegów (1200 stacji) to kilka minut.
