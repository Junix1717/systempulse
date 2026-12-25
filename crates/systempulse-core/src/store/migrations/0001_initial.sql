-- Esquema inicial del historial (tarea 4.1). Ver docs/DATABASE.md.
--
-- Convenciones:
-- * ts: inicio de la ventana en ms Unix UTC, multiplo de su duracion.
-- * n: muestras del sampler en la ventana. Los agregados ponderan por n.
-- * NULL: sin dato. Nunca 0.
-- * *_bps en bytes por segundo, *_pct y cpu_* en % (0-100), frecuencias en MHz.
-- * STRICT: SQLite rechaza valores de otro tipo en vez de convertirlos.

-- Unidades: la letra sola no basta, porque dos pendrives pueden usar la misma.
CREATE TABLE disks (
    id          INTEGER PRIMARY KEY,
    mount_point TEXT NOT NULL,
    label       TEXT NOT NULL,
    UNIQUE (mount_point, label)
) STRICT;

-- Interfaces de red: el GUID sobrevive a los cambios de nombre.
CREATE TABLE interfaces (
    id   INTEGER PRIMARY KEY,
    guid TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL
) STRICT;

-- Nivel crudo: media y maximo de cada ventana de almacenamiento -----------------

-- Los totales de disco y red van aqui: el maximo de una suma no se puede obtener
-- de los maximos de cada dispositivo, que no ocurren a la vez.
CREATE TABLE system_raw (
    ts             INTEGER PRIMARY KEY,
    n              INTEGER NOT NULL CHECK (n > 0),
    cpu_avg        REAL,
    cpu_max        REAL,
    freq_avg       REAL,
    mem_used_avg   REAL,
    mem_used_max   INTEGER,
    mem_total      INTEGER,
    commit_avg     REAL,
    commit_limit   INTEGER,
    disk_read_avg  REAL,
    disk_read_max  REAL,
    disk_write_avg REAL,
    disk_write_max REAL,
    net_rx_avg     REAL,
    net_rx_max     REAL,
    net_tx_avg     REAL,
    net_tx_max     REAL
) STRICT;

CREATE TABLE disk_raw (
    disk_id     INTEGER NOT NULL REFERENCES disks (id),
    ts          INTEGER NOT NULL,
    n           INTEGER NOT NULL CHECK (n > 0),
    read_avg    REAL,
    read_max    REAL,
    write_avg   REAL,
    write_max   REAL,
    used_bytes  INTEGER,
    total_bytes INTEGER,
    PRIMARY KEY (disk_id, ts)
) STRICT, WITHOUT ROWID;

CREATE TABLE net_raw (
    iface_id INTEGER NOT NULL REFERENCES interfaces (id),
    ts       INTEGER NOT NULL,
    n        INTEGER NOT NULL CHECK (n > 0),
    rx_avg   REAL,
    rx_max   REAL,
    tx_avg   REAL,
    tx_max   REAL,
    PRIMARY KEY (iface_id, ts)
) STRICT, WITHOUT ROWID;

-- Nivel de 1 minuto: anade el minimo de CPU y memoria ---------------------------

CREATE TABLE system_1m (
    ts             INTEGER PRIMARY KEY,
    n              INTEGER NOT NULL CHECK (n > 0),
    cpu_avg        REAL,
    cpu_min        REAL,
    cpu_max        REAL,
    freq_avg       REAL,
    mem_used_avg   REAL,
    mem_used_min   REAL,
    mem_used_max   INTEGER,
    mem_total      INTEGER,
    commit_avg     REAL,
    commit_limit   INTEGER,
    disk_read_avg  REAL,
    disk_read_max  REAL,
    disk_write_avg REAL,
    disk_write_max REAL,
    net_rx_avg     REAL,
    net_rx_max     REAL,
    net_tx_avg     REAL,
    net_tx_max     REAL
) STRICT;

CREATE TABLE disk_1m (
    disk_id     INTEGER NOT NULL REFERENCES disks (id),
    ts          INTEGER NOT NULL,
    n           INTEGER NOT NULL CHECK (n > 0),
    read_avg    REAL,
    read_max    REAL,
    write_avg   REAL,
    write_max   REAL,
    used_bytes  INTEGER,
    total_bytes INTEGER,
    PRIMARY KEY (disk_id, ts)
) STRICT, WITHOUT ROWID;

CREATE TABLE net_1m (
    iface_id INTEGER NOT NULL REFERENCES interfaces (id),
    ts       INTEGER NOT NULL,
    n        INTEGER NOT NULL CHECK (n > 0),
    rx_avg   REAL,
    rx_max   REAL,
    tx_avg   REAL,
    tx_max   REAL,
    PRIMARY KEY (iface_id, ts)
) STRICT, WITHOUT ROWID;

-- Nivel de 1 hora: anade el percentil 95, que no se puede recalcular despues ----

CREATE TABLE system_1h (
    ts             INTEGER PRIMARY KEY,
    n              INTEGER NOT NULL CHECK (n > 0),
    cpu_avg        REAL,
    cpu_min        REAL,
    cpu_max        REAL,
    cpu_p95        REAL,
    freq_avg       REAL,
    mem_used_avg   REAL,
    mem_used_min   REAL,
    mem_used_max   INTEGER,
    mem_used_p95   REAL,
    mem_total      INTEGER,
    commit_avg     REAL,
    commit_limit   INTEGER,
    disk_read_avg  REAL,
    disk_read_max  REAL,
    disk_read_p95  REAL,
    disk_write_avg REAL,
    disk_write_max REAL,
    disk_write_p95 REAL,
    net_rx_avg     REAL,
    net_rx_max     REAL,
    net_rx_p95     REAL,
    net_tx_avg     REAL,
    net_tx_max     REAL,
    net_tx_p95     REAL
) STRICT;

CREATE TABLE disk_1h (
    disk_id     INTEGER NOT NULL REFERENCES disks (id),
    ts          INTEGER NOT NULL,
    n           INTEGER NOT NULL CHECK (n > 0),
    read_avg    REAL,
    read_max    REAL,
    read_p95    REAL,
    write_avg   REAL,
    write_max   REAL,
    write_p95   REAL,
    used_bytes  INTEGER,
    total_bytes INTEGER,
    PRIMARY KEY (disk_id, ts)
) STRICT, WITHOUT ROWID;

CREATE TABLE net_1h (
    iface_id INTEGER NOT NULL REFERENCES interfaces (id),
    ts       INTEGER NOT NULL,
    n        INTEGER NOT NULL CHECK (n > 0),
    rx_avg   REAL,
    rx_max   REAL,
    rx_p95   REAL,
    tx_avg   REAL,
    tx_max   REAL,
    tx_p95   REAL,
    PRIMARY KEY (iface_id, ts)
) STRICT, WITHOUT ROWID;

-- Hasta donde se ha agregado cada nivel -----------------------------------------

CREATE TABLE rollup_state (
    level    TEXT PRIMARY KEY CHECK (level IN ('1m', '1h')),
    until_ts INTEGER NOT NULL  -- exclusivo: todo lo anterior ya esta agregado
) STRICT, WITHOUT ROWID;
