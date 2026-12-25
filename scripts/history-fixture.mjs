// Historial sintético para los scripts de verificación. Solo se usa sobre la base de
// una carpeta temporal que ya creó la app: borra lo que hubiera en los niveles.
import { DatabaseSync } from 'node:sqlite';

const HOUR = 3_600_000;

/** Llena los tres niveles hasta ahora, como si la app llevara 31 días abierta. */
export function fillHistory(database, now) {
  const db = new DatabaseSync(database);
  try {
    db.exec(`BEGIN;
      DELETE FROM system_raw; DELETE FROM disk_raw; DELETE FROM net_raw;
      INSERT OR IGNORE INTO disks (id, mount_point, label) VALUES (900, 'X:', 'Prueba');
      INSERT OR IGNORE INTO interfaces (id, guid, name) VALUES (900, 'prueba', 'Prueba');`);
    for (const [level, step, rows] of [
      ['raw', 5000, 36000],
      ['1m', 60000, 44640],
      ['1h', HOUR, 744],
    ]) {
      const last = Math.floor(now / step) * step - step;
      // Cada nivel tiene un tramo sin filas y, aparte, filas sueltas con NULL.
      const rowsSql = `WITH RECURSIVE s(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM s WHERE i < ${rows}),
        t AS (SELECT ${last} - i * ${step} AS ts, i, 3 + i % 4 AS n FROM s WHERE i % 400 > 25)`;
      db.exec(`${rowsSql} INSERT INTO system_${level} (ts, n, cpu_avg, cpu_max, mem_used_avg,
          mem_used_max, mem_total, disk_read_avg, disk_read_max, disk_write_avg, disk_write_max,
          net_rx_avg, net_rx_max, net_tx_avg, net_tx_max)
        SELECT ts, n, iif(i % 9 = 0, NULL, i * 37 % 91), iif(i % 9 = 0, NULL, i * 37 % 91 + 9),
          8e9 + i * 1000, 9000000000 + i, 16000000000, i * 7919 % 100003, i * 7919 % 100003 + 5,
          i % 777, i % 777 + 1, i % 555, i % 555 + 1, i % 333, i % 333 + 1 FROM t;
        ${rowsSql} INSERT INTO disk_${level} (disk_id, ts, n, read_avg, read_max, write_avg, write_max)
        SELECT 900, ts, n, i % 1234, i % 1234 + 1, i % 432, i % 432 + 1 FROM t;
        ${rowsSql} INSERT INTO net_${level} (iface_id, ts, n, rx_avg, rx_max, tx_avg, tx_max)
        SELECT 900, ts, n, i % 2345, i % 2345 + 1, i % 543, i % 543 + 1 FROM t;`);
    }
    const until = (width) => Math.floor(now / width) * width;
    db.exec(`INSERT OR REPLACE INTO rollup_state VALUES ('1m', ${until(60000)}), ('1h', ${until(HOUR)});
      COMMIT;`);
  } finally {
    db.close();
  }
}
