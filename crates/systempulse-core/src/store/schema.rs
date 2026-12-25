//! Versiones del esquema y su aplicación (D15, ADR 0008).
//!
//! La versión vive en `user_version`, un entero que SQLite reserva en la cabecera
//! del archivo para la aplicación. Una base nueva empieza en 0, y la migración
//! `n` (contando desde 1) la lleva de la versión `n - 1` a la `n`.

use rusqlite::{Connection, TransactionBehavior};
use tracing::info;

use crate::error::StoreError;

/// Migraciones en orden. **Una ya publicada no se modifica nunca:** las bases
/// que la aplicaron no la vuelven a ejecutar. Los cambios van en una nueva.
///
/// `include_str!` mete el texto en el ejecutable al compilar: la app no necesita
/// los archivos `.sql` para funcionar.
const MIGRATIONS: &[&str] = &[include_str!("migrations/0001_initial.sql")];

/// Comprueba, sin escribir nada, que esta versión de la app conoce el esquema.
pub(super) fn check_version(connection: &Connection) -> Result<(), StoreError> {
    supported_version(connection, MIGRATIONS).map(drop)
}

/// `true` si la base tiene ya el esquema completo. Quien solo lee no puede migrar.
pub(super) fn is_current(connection: &Connection) -> Result<bool, StoreError> {
    Ok(supported_version(connection, MIGRATIONS)? == latest(MIGRATIONS))
}

/// Aplica las migraciones que falten.
pub(super) fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    apply(connection, MIGRATIONS)
}

fn latest(migrations: &[&str]) -> i64 {
    i64::try_from(migrations.len()).unwrap_or(i64::MAX)
}

/// La versión actual, si está entre 0 y la última de `migrations`.
fn supported_version(connection: &Connection, migrations: &[&str]) -> Result<i64, StoreError> {
    let found = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let supported = latest(migrations);
    if (0..=supported).contains(&found) {
        Ok(found)
    } else {
        Err(StoreError::UnsupportedVersion { found, supported })
    }
}

/// Aplica cada migración pendiente en su propia transacción.
///
/// Si una falla, `?` sale de la función y `Transaction` deshace sus cambios al
/// soltarse (`Drop`). El número de versión se escribe dentro de la misma
/// transacción, así que el esquema y su versión cambian a la vez o no cambian.
fn apply(connection: &mut Connection, migrations: &[&str]) -> Result<(), StoreError> {
    loop {
        // Lo normal es no tener nada pendiente: se evita pedir el bloqueo.
        if supported_version(connection, migrations)? == latest(migrations) {
            return Ok(());
        }
        // `Immediate` toma ya el bloqueo de escritura. Otra instancia pudo migrar
        // mientras se esperaba: por eso se vuelve a leer la versión dentro.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = supported_version(&transaction, migrations)?;
        let next = usize::try_from(current)
            .ok()
            .and_then(|index| migrations.get(index));
        let Some(sql) = next else {
            return Ok(());
        };
        let version = current + 1;
        transaction
            .execute_batch(sql)
            .and_then(|()| transaction.pragma_update(None, "user_version", version))
            .and_then(|()| transaction.commit())
            .map_err(|source| StoreError::Migration { version, source })?;
        info!(version, "esquema de la base de datos actualizado");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .pragma_update(None, "foreign_keys", true)
            .unwrap();
        connection
    }

    fn version(connection: &Connection) -> i64 {
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    fn tables(connection: &Connection) -> Vec<String> {
        connection
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn an_empty_database_gets_every_table() {
        let mut connection = memory();
        migrate(&mut connection).unwrap();
        assert_eq!(version(&connection), latest(MIGRATIONS));
        assert_eq!(
            tables(&connection),
            [
                "disk_1h",
                "disk_1m",
                "disk_raw",
                "disks",
                "interfaces",
                "net_1h",
                "net_1m",
                "net_raw",
                "rollup_state",
                "system_1h",
                "system_1m",
                "system_raw"
            ]
        );
    }

    #[test]
    fn migrating_again_does_nothing() {
        let mut connection = memory();
        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();
        assert_eq!(version(&connection), latest(MIGRATIONS));
    }

    #[test]
    fn an_existing_database_only_gets_what_is_missing_and_keeps_its_data() {
        let mut connection = memory();
        migrate(&mut connection).unwrap();
        connection
            .execute(
                "INSERT INTO system_raw (ts, n, cpu_avg) VALUES (5000, 5, 20.0)",
                [],
            )
            .unwrap();

        // Una versión futura de la app, con una migración más.
        let mut future = MIGRATIONS.to_vec();
        future.push("ALTER TABLE system_raw ADD COLUMN extra REAL;");
        apply(&mut connection, &future).unwrap();

        assert_eq!(version(&connection), latest(&future));
        let row: (f64, Option<f64>) = connection
            .query_row("SELECT cpu_avg, extra FROM system_raw", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, (20.0, None));
    }

    #[test]
    fn a_migration_that_fails_halfway_leaves_no_changes() {
        let mut connection = memory();
        let good = "CREATE TABLE a (x INTEGER); INSERT INTO a VALUES (1);";
        // Crea una tabla, borra datos y después falla.
        let bad = "CREATE TABLE b (x INTEGER); DELETE FROM a; INSERT INTO no_existe VALUES (1);";
        let err = apply(&mut connection, &[good, bad]).unwrap_err();
        assert!(
            matches!(err, StoreError::Migration { version: 2, .. }),
            "{err}"
        );
        assert_eq!(version(&connection), 1, "la primera sí se aplicó");
        assert_eq!(tables(&connection), ["a"]);
        let rows: i64 = connection
            .query_row("SELECT count(*) FROM a", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);

        // Corregida, continúa desde donde quedó.
        apply(&mut connection, &[good, "CREATE TABLE b (x INTEGER);"]).unwrap();
        assert_eq!(tables(&connection), ["a", "b"]);
    }

    #[test]
    fn versions_out_of_range_are_rejected() {
        for found in [-1, latest(MIGRATIONS) + 1] {
            let mut connection = memory();
            connection
                .pragma_update(None, "user_version", found)
                .unwrap();
            let err = migrate(&mut connection).unwrap_err();
            assert!(
                matches!(err, StoreError::UnsupportedVersion { found: f, .. } if f == found),
                "{err}"
            );
            assert!(tables(&connection).is_empty());
        }
    }

    /// Las reglas del esquema que protegen los datos.
    #[test]
    fn the_schema_rejects_invalid_rows() {
        let mut connection = memory();
        migrate(&mut connection).unwrap();
        connection
            .execute_batch(
                "INSERT INTO disks (id, mount_point, label) VALUES (1, 'E:', 'FOTOS');
                 INSERT INTO disks (id, mount_point, label) VALUES (2, 'E:', 'MUSICA');
                 INSERT INTO disk_raw (disk_id, ts, n) VALUES (1, 0, 5);
                 INSERT INTO disk_raw (disk_id, ts, n) VALUES (2, 0, 5);",
            )
            .unwrap();
        for (why, sql) in [
            (
                "unidad repetida",
                "INSERT INTO disks (mount_point, label) VALUES ('E:', 'FOTOS')",
            ),
            (
                "unidad inexistente",
                "INSERT INTO disk_raw (disk_id, ts, n) VALUES (9, 0, 5)",
            ),
            (
                "interfaz inexistente",
                "INSERT INTO net_raw (iface_id, ts, n) VALUES (9, 0, 5)",
            ),
            (
                "ventana repetida",
                "INSERT INTO disk_raw (disk_id, ts, n) VALUES (1, 0, 5)",
            ),
            (
                "ventana sin muestras",
                "INSERT INTO system_raw (ts, n) VALUES (0, 0)",
            ),
            (
                "texto en un número",
                "INSERT INTO system_raw (ts, n, cpu_avg) VALUES (0, 1, 'x')",
            ),
            (
                "nivel desconocido",
                "INSERT INTO rollup_state VALUES ('1d', 0)",
            ),
        ] {
            assert!(connection.execute(sql, []).is_err(), "aceptó: {why}");
        }
    }
}
