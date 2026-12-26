//! Opens a database like the panel does. `tests/comparison/upgrade` uses it.

use std::{
    env,
    error::Error,
    io::{self, Write},
    path::PathBuf,
};

use jiff::Timestamp;
use perigee_store::{Store, StoreError};

fn main() -> Result<(), Box<dyn Error>> {
    let path: PathBuf = env::args_os()
        .nth(1)
        .ok_or("usage: open <database>")?
        .into();
    let mut store = Store::open(&path, "wg0".parse()?, true, Timestamp::now())?;
    let clients = store.read(|tables| {
        tables.interfaces().get()?;
        tables.interfaces().hooks()?;
        tables.interfaces().defaults()?;
        tables.users().all()?;
        Ok::<_, StoreError>(tables.clients().all()?.len())
    })?;
    writeln!(io::stdout(), "{clients} clients")?;
    Ok(())
}
