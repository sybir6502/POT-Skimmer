//! User interface translations. English is the default.

use clap::ValueEnum;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "lower")]
pub enum Lang {
    En,
    Pl,
    It,
    De,
    Es,
    #[value(alias = "ua")]
    Uk,
    Hr,
}

impl Lang {
    pub const ALL: [Lang; 7] = [Lang::En, Lang::Pl, Lang::It, Lang::De, Lang::Es, Lang::Uk, Lang::Hr];

    /// Language name in the language itself.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pl => "Polski",
            Lang::It => "Italiano",
            Lang::De => "Deutsch",
            Lang::Es => "Español",
            Lang::Uk => "Українська",
            Lang::Hr => "Hrvatski",
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        Lang::from_str(s.trim(), true).ok()
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(l: Lang) {
    LANG.store(l as u8, Ordering::Relaxed);
}

pub fn get() -> Lang {
    Lang::ALL[LANG.load(Ordering::Relaxed) as usize]
}

/// Translated text for message `m` in the current language.
pub fn t(m: M) -> &'static str {
    table(m)[get() as usize]
}

/// Translated text with `{0}`, `{1}`, … replaced by `args`.
pub fn tf(m: M, args: &[&dyn Display]) -> String {
    let mut s = t(m).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

#[derive(Clone, Copy, Debug)]
pub enum M {
    // command line
    About,
    CmdGui,
    CmdDecode,
    CmdGen,
    ArgSource,
    ArgFile,
    ArgFormat,
    ArgRate,
    ArgFreq,
    ArgSpan,
    ArgInputCenter,
    ArgLna,
    ArgVga,
    ArgAmp,
    ArgLoOffset,
    ArgRealtime,
    ArgLoop,
    ArgTelnetPort,
    ArgMycall,
    ArgLang,
    GenOut,
    GenCenter,
    GenSeconds,
    GenNoise,
    GenSnrOffset,
    GenSeed,
    // runtime messages
    ErrHackrfSpawn,
    ErrOpenFile,
    ErrOutOfRange,
    ErrFileNeedsPath,
    StatusDecoding,
    StatusOverrun,
    StatusEnd,
    TelnetListening,
    TelnetOpenErr,
    LiveSummary,
    ChannelsHeader,
    // GUI
    WinTitle,
    TelnetErrShort,
    NoHackrf,
    Source,
    SrcFile,
    RecCenter,
    Band,
    Center,
    Width,
    Apply,
    Stop,
    Start,
    StatusLine,
    Decoded,
    Spots,
    Call,
    Language,
    ClusterStatus,
    Spotter,
    Comment,
    SendSpot,
    ErrMiriSpawn,
    NoMiriSdr,
    ArgRspGain,
    Gain,
    ErrRtlSpawn,
    NoRtlSdr,
    ArgRtlGain,
    ArgRtlDirect,
    ArgUpconverter,
    DirectSampling,
    Upconverter,
}

/// Order: en, pl, it, de, es, uk, hr.
fn table(m: M) -> [&'static str; 7] {
    use M::*;
    match m {
        About => [
            "Multi-channel CW decoder (skimmer) for SDR receivers",
            "Wielokanałowy dekoder CW (skimmer) dla odbiorników SDR",
            "Decodificatore CW multicanale (skimmer) per ricevitori SDR",
            "Mehrkanal-CW-Decoder (Skimmer) für SDR-Empfänger",
            "Decodificador CW multicanal (skimmer) para receptores SDR",
            "Багатоканальний декодер CW (скімер) для SDR-приймачів",
            "Višekanalni CW dekoder (skimmer) za SDR prijamnike",
        ],
        CmdGui => [
            "Graphical window with waterfall and list of decoded stations (default)",
            "Okno graficzne z waterfallem i listą dekodowanych stacji (domyślnie)",
            "Finestra grafica con waterfall ed elenco delle stazioni decodificate (predefinito)",
            "Grafisches Fenster mit Wasserfall und Liste der dekodierten Stationen (Standard)",
            "Ventana gráfica con cascada y lista de estaciones decodificadas (predeterminado)",
            "Графічне вікно з водоспадом і списком декодованих станцій (типово)",
            "Grafički prozor s waterfallom i popisom dekodiranih stanica (zadano)",
        ],
        CmdDecode => [
            "Decode in the terminal: prints spots, channel texts at the end",
            "Dekodowanie w terminalu: wypisuje spoty, na końcu teksty kanałów",
            "Decodifica nel terminale: stampa gli spot e, alla fine, i testi dei canali",
            "Dekodierung im Terminal: gibt Spots aus, am Ende die Kanaltexte",
            "Decodificación en el terminal: muestra los spots y, al final, los textos de los canales",
            "Декодування в терміналі: виводить споти, наприкінці — тексти каналів",
            "Dekodiranje u terminalu: ispisuje spotove, na kraju tekstove kanala",
        ],
        CmdGen => [
            "Generate a test IQ signal with several CW stations",
            "Generuje testowy sygnał IQ z kilkoma stacjami CW",
            "Genera un segnale IQ di prova con diverse stazioni CW",
            "Erzeugt ein IQ-Testsignal mit mehreren CW-Stationen",
            "Genera una señal IQ de prueba con varias estaciones CW",
            "Генерує тестовий IQ-сигнал із кількома CW-станціями",
            "Generira testni IQ signal s nekoliko CW stanica",
        ],
        ArgSource => [
            "IQ sample source",
            "Źródło próbek IQ",
            "Sorgente dei campioni IQ",
            "Quelle der IQ-Samples",
            "Fuente de muestras IQ",
            "Джерело IQ-відліків",
            "Izvor IQ uzoraka",
        ],
        ArgFile => [
            "IQ file (for --source file)",
            "Plik IQ (dla --source file)",
            "File IQ (per --source file)",
            "IQ-Datei (für --source file)",
            "Archivo IQ (para --source file)",
            "IQ-файл (для --source file)",
            "IQ datoteka (za --source file)",
        ],
        ArgFormat => [
            "Sample format of file/stdin",
            "Format próbek pliku/stdin",
            "Formato dei campioni del file/stdin",
            "Sample-Format der Datei/stdin",
            "Formato de muestras del archivo/stdin",
            "Формат відліків файлу/stdin",
            "Format uzoraka datoteke/stdin",
        ],
        ArgRate => [
            "Input sample rate [Hz]",
            "Częstotliwość próbkowania wejścia [Hz]",
            "Frequenza di campionamento in ingresso [Hz]",
            "Eingangs-Abtastrate [Hz]",
            "Frecuencia de muestreo de entrada [Hz]",
            "Частота дискретизації входу [Гц]",
            "Ulazna frekvencija uzorkovanja [Hz]",
        ],
        ArgFreq => [
            "Centre of the decoded band [kHz]",
            "Środek dekodowanego pasma [kHz]",
            "Centro della banda decodificata [kHz]",
            "Mitte des dekodierten Bereichs [kHz]",
            "Centro de la banda decodificada [kHz]",
            "Центр декодованої смуги [кГц]",
            "Središte dekodiranog pojasa [kHz]",
        ],
        ArgSpan => [
            "Width of the decoded band [kHz]",
            "Szerokość dekodowanego pasma [kHz]",
            "Larghezza della banda decodificata [kHz]",
            "Breite des dekodierten Bereichs [kHz]",
            "Ancho de la banda decodificada [kHz]",
            "Ширина декодованої смуги [кГц]",
            "Širina dekodiranog pojasa [kHz]",
        ],
        ArgInputCenter => [
            "Centre frequency of the file/stdin recording [kHz] (default = --freq)",
            "Częstotliwość środkowa nagrania pliku/stdin [kHz] (domyślnie = --freq)",
            "Frequenza centrale della registrazione file/stdin [kHz] (predefinita = --freq)",
            "Mittenfrequenz der Datei-/stdin-Aufnahme [kHz] (Standard = --freq)",
            "Frecuencia central de la grabación de archivo/stdin [kHz] (por defecto = --freq)",
            "Центральна частота запису файлу/stdin [кГц] (типово = --freq)",
            "Središnja frekvencija snimke datoteke/stdin [kHz] (zadano = --freq)",
        ],
        ArgLna => [
            "HackRF: LNA gain (0-40, step 8)",
            "HackRF: wzmocnienie LNA (0-40, krok 8)",
            "HackRF: guadagno LNA (0-40, passo 8)",
            "HackRF: LNA-Verstärkung (0-40, Schritt 8)",
            "HackRF: ganancia LNA (0-40, paso 8)",
            "HackRF: підсилення LNA (0-40, крок 8)",
            "HackRF: pojačanje LNA (0-40, korak 8)",
        ],
        ArgVga => [
            "HackRF: VGA gain (0-62, step 2)",
            "HackRF: wzmocnienie VGA (0-62, krok 2)",
            "HackRF: guadagno VGA (0-62, passo 2)",
            "HackRF: VGA-Verstärkung (0-62, Schritt 2)",
            "HackRF: ganancia VGA (0-62, paso 2)",
            "HackRF: підсилення VGA (0-62, крок 2)",
            "HackRF: pojačanje VGA (0-62, korak 2)",
        ],
        ArgAmp => [
            "HackRF: enable RF preamplifier (+14 dB)",
            "HackRF: włącz przedwzmacniacz RF (+14 dB)",
            "HackRF: attiva il preamplificatore RF (+14 dB)",
            "HackRF: HF-Vorverstärker einschalten (+14 dB)",
            "HackRF: activar el preamplificador de RF (+14 dB)",
            "HackRF: увімкнути ВЧ-передпідсилювач (+14 дБ)",
            "HackRF: uključi RF predpojačalo (+14 dB)",
        ],
        ArgLoOffset => [
            "HackRF: tuning offset from band centre [kHz] (avoids the DC spike)",
            "HackRF: przesunięcie strojenia od środka pasma [kHz] (omija pik DC)",
            "HackRF: scostamento di sintonia dal centro banda [kHz] (evita il picco DC)",
            "HackRF: Abstimmversatz zur Bereichsmitte [kHz] (vermeidet die DC-Spitze)",
            "HackRF: desplazamiento de sintonía respecto al centro de banda [kHz] (evita el pico de DC)",
            "HackRF: зсув налаштування від центру смуги [кГц] (оминає пік DC)",
            "HackRF: pomak ugađanja od središta pojasa [kHz] (izbjegava DC vršak)",
        ],
        ArgRealtime => [
            "File: play back in real time",
            "Plik: odtwarzanie w czasie rzeczywistym",
            "File: riproduzione in tempo reale",
            "Datei: Wiedergabe in Echtzeit",
            "Archivo: reproducción en tiempo real",
            "Файл: відтворення в реальному часі",
            "Datoteka: reprodukcija u stvarnom vremenu",
        ],
        ArgLoop => [
            "File: play back in a loop",
            "Plik: odtwarzanie w pętli",
            "File: riproduzione in loop",
            "Datei: Wiedergabe in Schleife",
            "Archivo: reproducción en bucle",
            "Файл: відтворення по колу",
            "Datoteka: reprodukcija u petlji",
        ],
        ArgTelnetPort => [
            "DX cluster node (telnet) port, 0 = disabled",
            "Port węzła DX cluster (telnet), 0 = wyłączony",
            "Porta del nodo DX cluster (telnet), 0 = disattivato",
            "Port des DX-Cluster-Knotens (Telnet), 0 = aus",
            "Puerto del nodo DX cluster (telnet), 0 = desactivado",
            "Порт вузла DX-кластера (telnet), 0 = вимкнено",
            "Port čvora DX clustera (telnet), 0 = isključen",
        ],
        ArgMycall => [
            "Your callsign: DX cluster node name and spotter of skimmer spots",
            "Twój znak: nazwa węzła DX cluster i spotter spotów skimmera",
            "Il tuo nominativo: nome del nodo DX cluster e spotter degli spot dello skimmer",
            "Dein Rufzeichen: Name des DX-Cluster-Knotens und Spotter der Skimmer-Spots",
            "Tu indicativo: nombre del nodo DX cluster y spotter de los spots del skimmer",
            "Ваш позивний: назва вузла DX-кластера і спотер спотів скімера",
            "Vaš pozivni znak: naziv čvora DX clustera i spotter spotova skimmera",
        ],
        ArgLang => [
            "Interface language: en, pl, it, de, es, uk, hr",
            "Język interfejsu: en, pl, it, de, es, uk, hr",
            "Lingua dell'interfaccia: en, pl, it, de, es, uk, hr",
            "Sprache der Oberfläche: en, pl, it, de, es, uk, hr",
            "Idioma de la interfaz: en, pl, it, de, es, uk, hr",
            "Мова інтерфейсу: en, pl, it, de, es, uk, hr",
            "Jezik sučelja: en, pl, it, de, es, uk, hr",
        ],
        GenOut => [
            "Output file (\"-\" = stdout)",
            "Plik wyjściowy (\"-\" = stdout)",
            "File di uscita (\"-\" = stdout)",
            "Ausgabedatei (\"-\" = stdout)",
            "Archivo de salida (\"-\" = stdout)",
            "Вихідний файл (\"-\" = stdout)",
            "Izlazna datoteka (\"-\" = stdout)",
        ],
        GenCenter => [
            "Centre frequency of the recording [kHz]",
            "Częstotliwość środkowa nagrania [kHz]",
            "Frequenza centrale della registrazione [kHz]",
            "Mittenfrequenz der Aufnahme [kHz]",
            "Frecuencia central de la grabación [kHz]",
            "Центральна частота запису [кГц]",
            "Središnja frekvencija snimke [kHz]",
        ],
        GenSeconds => [
            "Length [s]",
            "Długość [s]",
            "Durata [s]",
            "Länge [s]",
            "Duración [s]",
            "Тривалість [с]",
            "Trajanje [s]",
        ],
        GenNoise => [
            "Noise RMS level (full scale = 1)",
            "Poziom szumu RMS (pełna skala = 1)",
            "Livello RMS del rumore (fondo scala = 1)",
            "RMS-Rauschpegel (Vollaussteuerung = 1)",
            "Nivel RMS del ruido (escala completa = 1)",
            "Рівень шуму RMS (повна шкала = 1)",
            "RMS razina šuma (puna skala = 1)",
        ],
        GenSnrOffset => [
            "SNR offset applied to all stations [dB]",
            "Przesunięcie SNR wszystkich stacji [dB]",
            "Scostamento SNR di tutte le stazioni [dB]",
            "SNR-Versatz aller Stationen [dB]",
            "Desplazamiento de SNR de todas las estaciones [dB]",
            "Зсув SNR усіх станцій [дБ]",
            "Pomak SNR-a svih stanica [dB]",
        ],
        GenSeed => [
            "Random seed",
            "Ziarno generatora losowego",
            "Seme casuale",
            "Zufalls-Seed",
            "Semilla aleatoria",
            "Зерно генератора випадкових чисел",
            "Sjeme generatora slučajnih brojeva",
        ],
        ErrHackrfSpawn => [
            "cannot start hackrf_transfer (install: sudo apt install hackrf)",
            "nie można uruchomić hackrf_transfer (zainstaluj: sudo apt install hackrf)",
            "impossibile avviare hackrf_transfer (installa: sudo apt install hackrf)",
            "hackrf_transfer kann nicht gestartet werden (installieren: sudo apt install hackrf)",
            "no se puede iniciar hackrf_transfer (instale: sudo apt install hackrf)",
            "не вдається запустити hackrf_transfer (встановіть: sudo apt install hackrf)",
            "nije moguće pokrenuti hackrf_transfer (instalirajte: sudo apt install hackrf)",
        ],
        ErrOpenFile => [
            "cannot open {0}",
            "nie można otworzyć {0}",
            "impossibile aprire {0}",
            "{0} kann nicht geöffnet werden",
            "no se puede abrir {0}",
            "не вдається відкрити {0}",
            "nije moguće otvoriti {0}",
        ],
        ErrOutOfRange => [
            "band {0} kHz lies outside the received range (centre {1} kHz, ±{2} kHz)",
            "pasmo {0} kHz leży poza zakresem odbieranego sygnału (środek {1} kHz, ±{2} kHz)",
            "la banda {0} kHz è fuori dall'intervallo ricevuto (centro {1} kHz, ±{2} kHz)",
            "Bereich {0} kHz liegt außerhalb des empfangenen Spektrums (Mitte {1} kHz, ±{2} kHz)",
            "la banda {0} kHz está fuera del rango recibido (centro {1} kHz, ±{2} kHz)",
            "смуга {0} кГц поза діапазоном прийому (центр {1} кГц, ±{2} кГц)",
            "pojas {0} kHz je izvan primljenog raspona (središte {1} kHz, ±{2} kHz)",
        ],
        ErrFileNeedsPath => [
            "--source file requires --file",
            "--source file wymaga --file",
            "--source file richiede --file",
            "--source file erfordert --file",
            "--source file requiere --file",
            "--source file потребує --file",
            "--source file zahtijeva --file",
        ],
        StatusDecoding => [
            "Decoding {0}–{1} kHz",
            "Dekodowanie {0}–{1} kHz",
            "Decodifica {0}–{1} kHz",
            "Dekodiere {0}–{1} kHz",
            "Decodificando {0}–{1} kHz",
            "Декодування {0}–{1} кГц",
            "Dekodiranje {0}–{1} kHz",
        ],
        StatusOverrun => [
            "Warning: CPU cannot keep up, dropping samples",
            "Uwaga: procesor nie nadąża, gubię próbki",
            "Attenzione: la CPU non tiene il passo, campioni persi",
            "Warnung: CPU kommt nicht nach, Samples werden verworfen",
            "Atención: la CPU no da abasto, se pierden muestras",
            "Увага: процесор не встигає, відліки втрачаються",
            "Upozorenje: procesor ne stiže, uzorci se gube",
        ],
        StatusEnd => [
            "End of data stream",
            "Koniec strumienia danych",
            "Fine del flusso di dati",
            "Ende des Datenstroms",
            "Fin del flujo de datos",
            "Кінець потоку даних",
            "Kraj toka podataka",
        ],
        TelnetListening => [
            "DX cluster node {1} listening on port {0}",
            "Węzeł DX cluster {1} nasłuchuje na porcie {0}",
            "Nodo DX cluster {1} in ascolto sulla porta {0}",
            "DX-Cluster-Knoten {1} lauscht auf Port {0}",
            "Nodo DX cluster {1} escuchando en el puerto {0}",
            "Вузол DX-кластера {1} слухає порт {0}",
            "Čvor DX clustera {1} sluša na portu {0}",
        ],
        TelnetOpenErr => [
            "DX cluster: cannot open port {0}: {1}",
            "DX cluster: nie można otworzyć portu {0}: {1}",
            "DX cluster: impossibile aprire la porta {0}: {1}",
            "DX-Cluster: Port {0} kann nicht geöffnet werden: {1}",
            "DX cluster: no se puede abrir el puerto {0}: {1}",
            "DX-кластер: не вдається відкрити порт {0}: {1}",
            "DX cluster: nije moguće otvoriti port {0}: {1}",
        ],
        LiveSummary => [
            "--- {0} channels, DSP load {1}% ---",
            "--- kanałów: {0}, obciążenie DSP {1}% ---",
            "--- {0} canali, carico DSP {1}% ---",
            "--- {0} Kanäle, DSP-Last {1}% ---",
            "--- {0} canales, carga DSP {1}% ---",
            "--- каналів: {0}, навантаження DSP {1}% ---",
            "--- kanala: {0}, opterećenje DSP-a {1}% ---",
        ],
        ChannelsHeader => [
            "=== Channels ({0}) ===",
            "=== Kanały ({0}) ===",
            "=== Canali ({0}) ===",
            "=== Kanäle ({0}) ===",
            "=== Canales ({0}) ===",
            "=== Канали ({0}) ===",
            "=== Kanali ({0}) ===",
        ],
        WinTitle => [
            "Skimmer — multi-channel CW decoder",
            "Skimmer — wielokanałowy dekoder CW",
            "Skimmer — decodificatore CW multicanale",
            "Skimmer — Mehrkanal-CW-Decoder",
            "Skimmer — decodificador CW multicanal",
            "Skimmer — багатоканальний декодер CW",
            "Skimmer — višekanalni CW dekoder",
        ],
        TelnetErrShort => [
            "DX cluster: error ({0})",
            "DX cluster: błąd ({0})",
            "DX cluster: errore ({0})",
            "DX-Cluster: Fehler ({0})",
            "DX cluster: error ({0})",
            "DX-кластер: помилка ({0})",
            "DX cluster: greška ({0})",
        ],
        NoHackrf => [
            "hackrf_transfer not found. Install the package: sudo apt install hackrf",
            "Nie znaleziono hackrf_transfer. Zainstaluj pakiet: sudo apt install hackrf",
            "hackrf_transfer non trovato. Installa il pacchetto: sudo apt install hackrf",
            "hackrf_transfer nicht gefunden. Paket installieren: sudo apt install hackrf",
            "No se encontró hackrf_transfer. Instale el paquete: sudo apt install hackrf",
            "hackrf_transfer не знайдено. Встановіть пакет: sudo apt install hackrf",
            "hackrf_transfer nije pronađen. Instalirajte paket: sudo apt install hackrf",
        ],
        Source => ["Source:", "Źródło:", "Sorgente:", "Quelle:", "Fuente:", "Джерело:", "Izvor:"],
        SrcFile => ["IQ file", "Plik IQ", "File IQ", "IQ-Datei", "Archivo IQ", "IQ-файл", "IQ datoteka"],
        RecCenter => [
            "recording centre kHz:",
            "środek nagrania kHz:",
            "centro registrazione kHz:",
            "Aufnahmemitte kHz:",
            "centro de grabación kHz:",
            "центр запису кГц:",
            "središte snimke kHz:",
        ],
        Band => ["Band:", "Pasmo:", "Banda:", "Band:", "Banda:", "Діапазон:", "Pojas:"],
        Center => ["centre kHz:", "środek kHz:", "centro kHz:", "Mitte kHz:", "centro kHz:", "центр кГц:", "središte kHz:"],
        Width => ["width:", "szerokość:", "larghezza:", "Breite:", "ancho:", "ширина:", "širina:"],
        Apply => [
            "✔ Apply",
            "✔ Zastosuj",
            "✔ Applica",
            "✔ Übernehmen",
            "✔ Aplicar",
            "✔ Застосувати",
            "✔ Primijeni",
        ],
        Stop => ["⏹ Stop", "⏹ Stop", "⏹ Ferma", "⏹ Stopp", "⏹ Detener", "⏹ Стоп", "⏹ Zaustavi"],
        Start => ["▶ Start", "▶ Start", "▶ Avvia", "▶ Start", "▶ Iniciar", "▶ Старт", "▶ Pokreni"],
        StatusLine => [
            "channels: {0}   DSP: {1}%   input: {2} MS/s   {3}",
            "kanały: {0}   DSP: {1}%   wejście: {2} MS/s   {3}",
            "canali: {0}   DSP: {1}%   ingresso: {2} MS/s   {3}",
            "Kanäle: {0}   DSP: {1}%   Eingang: {2} MS/s   {3}",
            "canales: {0}   DSP: {1}%   entrada: {2} MS/s   {3}",
            "канали: {0}   DSP: {1}%   вхід: {2} MS/s   {3}",
            "kanali: {0}   DSP: {1}%   ulaz: {2} MS/s   {3}",
        ],
        Decoded => [
            "Decoded signals",
            "Dekodowane sygnały",
            "Segnali decodificati",
            "Dekodierte Signale",
            "Señales decodificadas",
            "Декодовані сигнали",
            "Dekodirani signali",
        ],
        Spots => ["Spots ({0})", "Spoty ({0})", "Spot ({0})", "Spots ({0})", "Spots ({0})", "Споти ({0})", "Spotovi ({0})"],
        Call => ["Call", "Znak", "Nominativo", "Rufzeichen", "Indicativo", "Позивний", "Pozivni znak"],
        Language => ["Language:", "Język:", "Lingua:", "Sprache:", "Idioma:", "Мова:", "Jezik:"],
        ClusterStatus => [
            "DX cluster :{0}, users: {1}",
            "DX cluster :{0}, użytkownicy: {1}",
            "DX cluster :{0}, utenti: {1}",
            "DX-Cluster :{0}, Benutzer: {1}",
            "DX cluster :{0}, usuarios: {1}",
            "DX-кластер :{0}, користувачі: {1}",
            "DX cluster :{0}, korisnici: {1}",
        ],
        Spotter => ["Spotter", "Spotter", "Spotter", "Spotter", "Spotter", "Спотер", "Spotter"],
        Comment => ["Comment", "Komentarz", "Commento", "Kommentar", "Comentario", "Коментар", "Komentar"],
        SendSpot => [
            "📢 Spot {0} to cluster",
            "📢 Wyślij spot {0} do clustra",
            "📢 Invia spot {0} al cluster",
            "📢 Spot {0} an Cluster senden",
            "📢 Enviar spot {0} al cluster",
            "📢 Надіслати спот {0} у кластер",
            "📢 Pošalji spot {0} u cluster",
        ],
        ErrMiriSpawn => [
            "cannot start miri_sdr (install: sudo apt install miri-sdr)",
            "nie można uruchomić miri_sdr (zainstaluj: sudo apt install miri-sdr)",
            "impossibile avviare miri_sdr (installa: sudo apt install miri-sdr)",
            "miri_sdr kann nicht gestartet werden (installieren: sudo apt install miri-sdr)",
            "no se puede iniciar miri_sdr (instale: sudo apt install miri-sdr)",
            "не вдається запустити miri_sdr (встановіть: sudo apt install miri-sdr)",
            "nije moguće pokrenuti miri_sdr (instalirajte: sudo apt install miri-sdr)",
        ],
        NoMiriSdr => [
            "miri_sdr not found. Install the package: sudo apt install miri-sdr",
            "Nie znaleziono miri_sdr. Zainstaluj pakiet: sudo apt install miri-sdr",
            "miri_sdr non trovato. Installa il pacchetto: sudo apt install miri-sdr",
            "miri_sdr nicht gefunden. Paket installieren: sudo apt install miri-sdr",
            "No se encontró miri_sdr. Instale el paquete: sudo apt install miri-sdr",
            "miri_sdr не знайдено. Встановіть пакет: sudo apt install miri-sdr",
            "miri_sdr nije pronađen. Instalirajte paket: sudo apt install miri-sdr",
        ],
        ArgRspGain => [
            "RSP1: gain in dB (1–102)",
            "RSP1: wzmocnienie w dB (1–102)",
            "RSP1: guadagno in dB (1–102)",
            "RSP1: Verstärkung in dB (1–102)",
            "RSP1: ganancia en dB (1–102)",
            "RSP1: підсилення в дБ (1–102)",
            "RSP1: pojačanje u dB (1–102)",
        ],
        Gain => ["Gain dB", "Wzmocnienie dB", "Guadagno dB", "Verstärkung dB", "Ganancia dB", "Підсилення дБ", "Pojačanje dB"],
        ErrRtlSpawn => [
            "cannot start rtl_sdr (install: sudo apt install rtl-sdr)",
            "nie można uruchomić rtl_sdr (zainstaluj: sudo apt install rtl-sdr)",
            "impossibile avviare rtl_sdr (installa: sudo apt install rtl-sdr)",
            "rtl_sdr kann nicht gestartet werden (installieren: sudo apt install rtl-sdr)",
            "no se puede iniciar rtl_sdr (instale: sudo apt install rtl-sdr)",
            "не вдається запустити rtl_sdr (встановіть: sudo apt install rtl-sdr)",
            "nije moguće pokrenuti rtl_sdr (instalirajte: sudo apt install rtl-sdr)",
        ],
        NoRtlSdr => [
            "rtl_sdr not found. Install the package: sudo apt install rtl-sdr",
            "Nie znaleziono rtl_sdr. Zainstaluj pakiet: sudo apt install rtl-sdr",
            "rtl_sdr non trovato. Installa il pacchetto: sudo apt install rtl-sdr",
            "rtl_sdr nicht gefunden. Paket installieren: sudo apt install rtl-sdr",
            "No se encontró rtl_sdr. Instale el paquete: sudo apt install rtl-sdr",
            "rtl_sdr не знайдено. Встановіть пакет: sudo apt install rtl-sdr",
            "rtl_sdr nije pronađen. Instalirajte paket: sudo apt install rtl-sdr",
        ],
        ArgRtlGain => [
            "RTL-SDR: gain in dB (0 = automatic)",
            "RTL-SDR: wzmocnienie w dB (0 = automatyczne)",
            "RTL-SDR: guadagno in dB (0 = automatico)",
            "RTL-SDR: Verstärkung in dB (0 = automatisch)",
            "RTL-SDR: ganancia en dB (0 = automática)",
            "RTL-SDR: підсилення в дБ (0 = автоматично)",
            "RTL-SDR: pojačanje u dB (0 = automatsko)",
        ],
        ArgRtlDirect => [
            "RTL-SDR: direct sampling for HF (0 = off, 1 = I input, 2 = Q input, e.g. RTL-SDR Blog V3)",
            "RTL-SDR: bezpośrednie próbkowanie dla KF (0 = wył., 1 = wejście I, 2 = wejście Q, np. RTL-SDR Blog V3)",
            "RTL-SDR: campionamento diretto per HF (0 = spento, 1 = ingresso I, 2 = ingresso Q, es. RTL-SDR Blog V3)",
            "RTL-SDR: Direktabtastung für KW (0 = aus, 1 = Eingang I, 2 = Eingang Q, z. B. RTL-SDR Blog V3)",
            "RTL-SDR: muestreo directo para HF (0 = desactivado, 1 = entrada I, 2 = entrada Q, p. ej. RTL-SDR Blog V3)",
            "RTL-SDR: пряма оцифровка для КХ (0 = вимк., 1 = вхід I, 2 = вхід Q, напр. RTL-SDR Blog V3)",
            "RTL-SDR: izravno uzorkovanje za KV (0 = isključeno, 1 = ulaz I, 2 = ulaz Q, npr. RTL-SDR Blog V3)",
        ],
        ArgUpconverter => [
            "RTL-SDR: upconverter frequency [kHz], e.g. 125000 for Ham It Up (0 = none)",
            "RTL-SDR: częstotliwość konwertera [kHz], np. 125000 dla Ham It Up (0 = brak)",
            "RTL-SDR: frequenza dell'upconverter [kHz], es. 125000 per Ham It Up (0 = nessuno)",
            "RTL-SDR: Frequenz des Aufwärtskonverters [kHz], z. B. 125000 für Ham It Up (0 = keiner)",
            "RTL-SDR: frecuencia del conversor [kHz], p. ej. 125000 para Ham It Up (0 = ninguno)",
            "RTL-SDR: частота конвертера [кГц], напр. 125000 для Ham It Up (0 = немає)",
            "RTL-SDR: frekvencija konvertera [kHz], npr. 125000 za Ham It Up (0 = bez)",
        ],
        DirectSampling => [
            "Direct sampling",
            "Próbkowanie bezpośrednie",
            "Campionamento diretto",
            "Direktabtastung",
            "Muestreo directo",
            "Пряма оцифровка",
            "Izravno uzorkovanje",
        ],
        Upconverter => [
            "Upconverter kHz",
            "Konwerter kHz",
            "Upconverter kHz",
            "Konverter kHz",
            "Conversor kHz",
            "Конвертер кГц",
            "Konverter kHz",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        assert_eq!(Lang::parse("PL"), Some(Lang::Pl));
        assert_eq!(Lang::parse("ua"), Some(Lang::Uk));
        assert_eq!(Lang::parse("xx"), None);
        set(Lang::De);
        assert_eq!(tf(M::Spots, &[&3]), "Spots (3)");
        set(Lang::En);
        assert_eq!(tf(M::StatusDecoding, &[&"7000.0", &"7040.0"]), "Decoding 7000.0–7040.0 kHz");
    }
}
