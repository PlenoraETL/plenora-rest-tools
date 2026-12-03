# Plenora REST Tools

Plenora REST Tools è una libreria REST autoconsistente e indipendente dai
provider. Il motore è scritto in Rust ed è disponibile attraverso quattro
superfici pubbliche:

| Superficie | Artefatto | Uso |
| --- | --- | --- |
| Rust | plenora-rest-core | integrazione nativa e binding del runtime |
| CLI | plenora-rest (binario) | un processo per operazione, JSON su stdout (plenora-cli-v2) |
| Python | plenora-rest | SDK sincrono basato su una wheel ABI3 |
| Runtime Plenora | plenora.rest-tools | invocazione black-box tramite contratti versionati |

La versione corrente è quella dichiarata in `release-metadata.json` e negli
altri manifest versionati. Le operazioni e i payload pubblici usano contratti
v1; il catalogo delle capability usa Plenora Capabilities v2.

## Obiettivo

L'host descrive una richiesta tramite dati versionati. La libreria possiede
HTTP, TLS, DNS, autenticazione, retry, paginazione, polling, trasformazioni,
trasferimenti e stato di connessione.

~~~text
Host -> contratto v1 -> Plenora REST Tools -> servizio HTTP
Host <- risultato o errore tipizzato <- Plenora REST Tools
~~~

Il core non contiene adapter, preset o logica dedicata a OpenMeteo, Sister o
altri servizi. Le differenze tra provider sono configurazione del contratto.

## Operazioni pubbliche

La capability espone cinque operazioni stabili:

| Operazione | Comportamento |
| --- | --- |
| rest.test | esegue una richiesta e restituisce valore, metadati e metriche |
| rest.generate | genera record da una o più risposte, anche paginate |
| rest.enrich | arricchisce record conservandone ordine e contenuto |
| rest.download | trasferisce una risposta HTTP verso un artifact |
| rest.upload | invia un artifact come body raw o parte multipart |

Le operazioni accettano deadline assolute, cancellazione cooperativa e chiavi di
idempotenza. Il motore persistente conserva pool di connessioni, rate limiter,
cache, cookie jar e circuit breaker.

## Copertura attuale

Il motore implementa oggi:

- GET, HEAD, POST, PUT, PATCH, DELETE e OPTIONS, oltre a metodi custom
  autorizzati dall'host;
- parametri path, query, header, cookie e body con serializzazioni comuni;
- body JSON, form URL-encoded, multipart e raw;
- autenticazione Basic, Bearer, API key e flussi OAuth supportati dal contratto;
- risposte JSON, CSV, XML, NDJSON, testo UTF-8 e binario;
- retry con backoff e Retry-After, rate limit, cache HTTP, cookie e circuit
  breaker;
- paginazione per offset, pagina, cursore, link nel body e header Link;
- submit e polling di job REST asincroni, resume, recovery e cancellazione
  remota best-effort;
- batch, enrichment concorrente ordinato e trasformazioni di risposta;
- upload e download streaming con limiti, resume controllato e SHA-256;
- proxy esplicito e configurazione TLS autorizzata.

Una coda interna a un servizio è coperta quando il servizio espone submit,
stato e risultato tramite REST. La libreria non amministra direttamente Celery,
Redis, RabbitMQ, SQS o altri broker.

## SDK Python

Gli SDK sincrono `Engine` e asincrono `AsyncEngine` richiedono CPython 3.14 o successivo. Per ogni
piattaforma esiste una sola wheel ABI3 py314 (manylinux2014 x86_64 e Windows
x86_64), verificata installata su tutte queste versioni.

Installazione dalla working copy:

~~~powershell
python -m pip install .
~~~

Esempio provider-neutral:

~~~python
from plenora_rest import Engine

connection = {
    "url": "https://api.example.com/weather",
    "method": "GET",
    "parameters": [
        {
            "name": "latitude",
            "mode": "mapped",
            "source": "lat",
            "location": "query",
            "required": True,
        },
        {
            "name": "longitude",
            "mode": "mapped",
            "source": "lon",
            "location": "query",
            "required": True,
        },
    ],
    "response": {
        "output_mapping": [
            {"path": "current.temperature", "column": "temperature"}
        ]
    },
    "retry": {"max_attempts": 3},
    "requests_per_second": 10,
}

with Engine() as engine:
    result = engine.enrich(
        connection,
        [{"lat": 41.9028, "lon": 12.4964, "city": "Roma"}],
        concurrency=4,
        deadline="2099-01-01T00:00:00Z",
    )

if result["status"] == "failed":
    raise RuntimeError(result["errors"])
~~~

Lo SDK espone Engine, CancellationToken, PlenoraError, capability discovery e
tipi pubblici. Le operazioni normative sono test, generate, enrich, download e
upload; l'accesso JSON universale resta interno al binding nativo.

## CLI

Il binario plenora-rest implementa il contratto comune CLI 2.0
(plenora-cli-v2). Ogni comando operativo è una spellatura di un'operazione del
catalogo, eseguita con l'API pubblica di plenora-rest-core:

~~~text
plenora-rest --help
plenora-rest --version --format json
plenora-rest capabilities --format json
plenora-rest test|generate|enrich|download|upload --input REQUEST.json [--config ENGINE.json] --format json
~~~

- `--input` è la richiesta (ExecutionRequest v1, `-` per lo standard input):
  il suo `operation` deve coincidere con il comando, altrimenti
  OPERATION_MISMATCH prima di ogni rete.
- `--config` è un EngineConfig in JSON (campi sconosciuti rifiutati): è
  l'unico modo di abilitare reti private, proxy, file transfer con file_root
  e così via. Senza, valgono i default fail-closed descritti sotto.
- Con `--format json` il processo scrive esattamente un documento JSON e un
  newline su stdout e niente su stderr, anche in caso di panic. L'envelope
  porta `status`, `protocol_version: 2`, `component`, `component_version`,
  `contract` (il contratto di output del comando; `plenora-error-v1` per un
  comando non riconosciuto), `command` e `result` oppure `error`
  (plenora-error-v1).
- Un risultato `success` o `partial` è un envelope `ok` con l'intero
  ExecutionResult; un risultato `failed` è un envelope `error` con il primo
  errore e, se presenti, gli handle di recovery in `details.async_jobs`, come
  nel binding runtime.
- Exit code: 0 ok; 2 invalid_plan e invalid_configuration; 3 schema,
  data_mapping e unsupported; 4 resource_limit; 5 io, protocol,
  authentication, authorization, timeout e transient; 6 execution; 70
  internal; 130 cancelled. Ctrl-C (e SIGTERM su Unix) cancella l'operazione in
  modo cooperativo.
- Comandi e flag sconosciuti, valori mancanti, flag ripetuti e posizionali in
  più falliscono con exit 2; senza `--format json` il messaggio va su stderr.
  Nessun messaggio cita argomenti, path o contenuto dei file. I segreti non
  passano mai dalla riga di comando: stanno nel file della richiesta o nello
  standard input.

Le spellature dei comandi sono quelle del binding comune `bindings/cli-v1.json`
di plenora-contracts, che dalla v1.1.0 registra la CLI di rest-tools come
superficie facoltativa (decisione 0012). Vedi
[contracts/README.md](contracts/README.md#cli).

## Sicurezza predefinita

La configurazione iniziale è fail-closed:

- reti private e loopback sono bloccati;
- redirect, proxy e file transfer richiedono autorizzazione esplicita;
- i redirect autorizzati devono restare sulla stessa origin;
- TLS viene verificato;
- request, response e file hanno limiti distinti;
- header sensibili, credenziali, path locali e dettagli di trasporto non
  attraversano i risultati pubblici;
- il runtime accetta credential_ref e riferimenti artifact opachi invece di
  segreti o path inline.

I path locali sono disponibili soltanto per chiamanti Rust o Python in-process
che abilitano allow_file_transfers e configurano una file_root. Il runtime
risolve artifact_source e artifact_sink tramite risorse autorizzate dall'host.

## Supporto iniziale

| Area | Supporto dichiarato |
| --- | --- |
| Sistema | GNU/Linux manylinux2014 (glibc 2.17 o successiva); Windows x86_64 |
| Architettura | x86_64 |
| Rust | MSRV 1.98, target x86_64-unknown-linux-gnu e x86_64-pc-windows-msvc |
| Python | CPython 3.14, ABI3 py314, API sincrona e asincrona, wheel Linux e Windows |
| Distribuzione | crate, wheel e binari CLI (Linux x86_64, Windows x86_64) allegati alla GitHub Release |

Solo Linux e Windows sono supportati; le altre piattaforme sono rifiutate
in compilazione. ARM, musl e PyPy non fanno parte della matrice supportata attuale.
Le versioni CPython successive al minimo non sono ancora qualificate dai gate.

La base funzionale e i gate di qualità sono consolidati. Il go-live richiede
ancora la campagna operativa in staging, una release candidata e
l'integrazione canary in Plenora. Lo stato e i criteri sono mantenuti nella
[roadmap](docs/roadmap.md).

## Documentazione

- [Regole del repository](AGENTS.md)
- [Architettura e confini](docs/architecture.md)
- [Limiti e deviazioni](docs/limiti.md)
- [Contratti pubblici](contracts/README.md)
- [Sviluppo, verifica e release](docs/development.md)
- [Stato e strada verso la produzione](docs/roadmap.md)
- [Changelog](CHANGELOG.md)

## Verifica

Il gate self-contained usato anche dalla CI è:

~~~powershell
pwsh ./scripts/verify.ps1
~~~

Il comando valida contratti e compatibilità v1, MSRV, formato, Clippy, test
Rust (compresi i test black-box del binario CLI e i test di proprietà dei
parser dell'input remoto), wheel
installata e matrice ABI3 CPython 3.14. La CI (`ci.yml`) esegue la stessa
qualifica (`scripts/qualifica.py`) su Linux e, su Windows, il gruppo Rust con la
wheel win_amd64 installata su CPython 3.14. Le release aggiungono doppia build riproducibile, checksum,
SBOM e attestazioni. I target di fuzz degli stessi parser stanno in
[fuzz/](fuzz/README.md), con un workflow proprio.

La campagna operativa (smoke, carico con iniezione di guasti, soak) è separata
dal gate e si lancia con `scripts/campaign.sh` o con i workflow dei controlli
settimanali e delle campagne lunghe; vedi
[Campagna come codice](docs/roadmap.md#campagna-come-codice).

## Licenza

Proprietaria, vedi [LICENSE](LICENSE). Copyright (c) Plenora ETL. Tutti i
diritti riservati.

### SDK asincrono

```python
from plenora_rest import AsyncEngine

async def read_resource(connection):
    async with AsyncEngine() as engine:
        return await engine.generate(connection)
```

`AsyncEngine` espone le stesse operazioni e opzioni di `Engine`, oltre a
`capabilities`, `open_cookie_session`, `close_cookie_session` e `close` awaitable.
`is_closed` è una proprietà. Costruzione, serializzazione e I/O avvengono nel
worker, condividendo il percorso sincrono. Le sessioni cookie persistono nella
stessa istanza. La cancellazione del task segnala il token cooperativo e attende
la fine del worker anche con cancellazioni ripetute; non annulla effetti remoti
già avvenuti. Un token fornito dal chiamante viene cancellato insieme al task.

`await close()` chiude l'ammissione di nuove chiamate; le operazioni concorrenti
già ammesse continuano, con la stessa semantica del client sincrono.
