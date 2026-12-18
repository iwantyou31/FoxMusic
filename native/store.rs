use super::*;
use std::ffi::c_void;
extern "C" {
    fn db_open(path: *const c_char) -> *mut c_void;
    fn sqlite3_close(db: *mut c_void) -> i32;
    fn query_db(
        db: *mut c_void,
        sql: *const c_char,
        values: *const *const c_char,
        n: i32,
    ) -> *mut c_char;
}
pub struct Store(*mut c_void);
impl Drop for Store {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
type Result<T> = std::result::Result<T, String>;
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let ptr = unsafe { db_open(c(&path.to_string_lossy()).as_ptr()) };
        if ptr.is_null() {
            return Err("Не удалось открыть SQLite".into());
        }
        let db = Self(ptr);
        for sql in [
            "CREATE TABLE IF NOT EXISTS prefs(id INTEGER PRIMARY KEY, data TEXT NOT NULL)",
            "CREATE TABLE IF NOT EXISTS library(
                id INTEGER PRIMARY KEY, collection TEXT, uri TEXT, title TEXT,
                artist TEXT, album TEXT, UNIQUE(collection,uri,title,artist))",
            "CREATE TABLE IF NOT EXISTS listens(
                id INTEGER PRIMARY KEY, uri TEXT, title TEXT, artist TEXT,
                album TEXT, started INTEGER, last INTEGER, ms INTEGER DEFAULT 0)",
            "CREATE TABLE IF NOT EXISTS slices(
                play INTEGER, hour INTEGER, ms INTEGER, PRIMARY KEY(play,hour))",
            "CREATE TABLE IF NOT EXISTS artists(play INTEGER, name TEXT, PRIMARY KEY(play,name))",
            "CREATE INDEX IF NOT EXISTS by_hour ON slices(hour)",
        ] {
            db.q(sql, &[])?;
        }
        Ok(db)
    }
    fn q(&self, sql: &str, values: &[&str]) -> Result<V> {
        let strings: Vec<_> = values.iter().map(|s| c(s)).collect();
        let ptrs: Vec<_> = strings.iter().map(|s| s.as_ptr()).collect();
        let raw = unsafe {
            take(query_db(
                self.0,
                c(sql).as_ptr(),
                ptrs.as_ptr(),
                ptrs.len() as i32,
            ))
        };
        serde_json::from_str(&raw).map_err(|_| format!("Ошибка SQLite · {raw}"))
    }
    fn transaction<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.q("BEGIN IMMEDIATE", &[])?;
        let result = f();
        self.q(if result.is_ok() { "COMMIT" } else { "ROLLBACK" }, &[])?;
        result
    }
    pub fn prefs(&self) -> Result<V> {
        Ok(self.q("SELECT data FROM prefs WHERE id=1", &[])?[0].clone())
    }
    pub fn save(&self, v: &V) -> Result<()> {
        self.q(
            "INSERT OR REPLACE INTO prefs VALUES(1,?)",
            &[&v.to_string()],
        )?;
        Ok(())
    }
    pub fn library(&self) -> Result<V> {
        self.q("SELECT json_object('id',id,'collection',collection,'uri',uri,'title',title,'artist',artist,'album',album) FROM library ORDER BY id DESC",&[])
    }
    pub fn edit(&self, v: &V) -> Result<usize> {
        if v["cmd"] == "delete" {
            self.q(
                "DELETE FROM library WHERE id=?",
                &[&num(&v["id"]).to_string()],
            )?;
            return Ok(1);
        }
        let group = strval(&v["collection"]).trim();
        if group.is_empty() || group.len() > 240 {
            return Err("Проверьте название подборки".into());
        }
        let text = strval(&v["text"]);
        if text.lines().take(10001).count() > 10000 {
            return Err("В файле больше 10 000 строк".into());
        }
        if text.len() > 2_000_000 {
            return Err("Файл больше 2 МБ".into());
        }
        self.transaction(|| {
            let mut count = 0;
            for line in text
                .trim_start_matches('\u{feff}')
                .lines()
                .chain(text.is_empty().then_some(""))
                .take(10000)
            {
                let line = line.trim();
                let uri = spotify_uri(line).unwrap_or_default();
                let mut title = strval(&v["title"]).trim();
                let mut artist = strval(&v["artist"]);
                if title.is_empty() {
                    if !uri.is_empty() {
                        title = &uri
                    } else if let Some((a, t)) =
                        line.split_once(" - ").or_else(|| line.split_once(" — "))
                    {
                        artist = a.trim();
                        title = t.trim();
                        if artist.is_empty() || title.is_empty() {
                            continue;
                        }
                    } else {
                        continue;
                    }
                }
                if title.len() > 1024 || artist.len() > 1024 {
                    continue;
                }
                let sql = "INSERT OR IGNORE INTO library(collection,uri,title,artist,album)
 VALUES(?,?,?,?,?) RETURNING id";
                let result = self.q(sql, &[group, &uri, title, artist, strval(&v["album"])])?;
                if !result[0].is_null() {
                    count += 1
                }
            }
            Ok(count)
        })
    }
    pub fn history(&self) -> Result<V> {
        self.q("SELECT json_object('id',id,'title',title,'artist',artist,'album',album,'uri',uri,'last',last,'ms',ms) FROM listens WHERE ms>0 ORDER BY last DESC,id DESC LIMIT 500",&[])
    }
    pub fn stats(&self, period: i64) -> Result<V> {
        let days = [0, 6, 29, 364, 1000000][period.clamp(0, 4) as usize];
        let fmt = match period {
            0 => "%H",
            1 | 2 => "%d.%m",
            3 => "%Y-%m",
            _ => "%Y",
        };
        let base = "WITH plays AS (
            SELECT l.id,l.title,l.artist,s.hour,s.ms
            FROM slices s JOIN listens l ON s.play=l.id
            WHERE s.hour >= unixepoch('now','localtime','start of day',?1,'utc')/3600
        ), credited AS (
            SELECT p.id,a.name AS artist,p.ms FROM plays p JOIN artists a ON a.play=p.id
        )";
        let interval = format!("-{days} days");
        let run = |sql: &str| self.q(&format!("{base} {sql}"), &[&interval]);
        let total = run("SELECT json_object(
            'count',count(DISTINCT id),'ms',coalesce(sum(ms),0),
            'artists',(SELECT count(DISTINCT artist) FROM credited)) FROM plays")?;
        let artists = run(
            "SELECT json_object('artist',artist,'ms',sum(ms),'count',count(DISTINCT id))
            FROM credited GROUP BY artist ORDER BY count(DISTINCT id) DESC,sum(ms) DESC LIMIT 8",
        )?;
        let tracks=run("SELECT json_object('title',title,'artist',artist,'ms',sum(ms),'count',count(DISTINCT id))
            FROM plays GROUP BY title,artist ORDER BY count(DISTINCT id) DESC,sum(ms) DESC LIMIT 8")?;
        let chart=run(&format!("SELECT json_object(
            'x',strftime('{fmt}',hour*3600,'unixepoch','localtime'),'ms',sum(ms))
            FROM plays GROUP BY strftime('{fmt}',hour*3600,'unixepoch','localtime') ORDER BY min(hour)"))?;
        Ok(json!({"total":total[0],"artists":artists,"tracks":tracks,"chart":chart}))
    }
}
pub struct Counter {
    prev: V,
    last: Instant,
    session: Option<i64>,
    position: i64,
}
impl Counter {
    pub fn new() -> Self {
        Self {
            prev: V::Null,
            last: Instant::now(),
            session: None,
            position: 0,
        }
    }
    pub fn update(&mut self, db: &Store, p: &V, now: Instant, seek: bool) -> Result<()> {
        let elapsed = now.duration_since(self.last).as_millis() as i64;
        let old = std::mem::replace(&mut self.prev, p.clone());
        self.last = now;
        let m = &old["Metadata"];
        let new = &p["Metadata"];
        let pos = num(&p["Position"]);
        let len = num(&m["mpris:length"]);
        let repeat = !seek
            && len > 0
            && self.position > len - 6_000_000
            && pos < 6_000_000
            && p["Position"].is_number()
            && self.position > pos
            && old["PlaybackStatus"] == "Playing";
        let key = "mpris:trackid";
        let changed = if !m[key].is_null() && !new[key].is_null() {
            m[key] != new[key]
        } else {
            ["xesam:title", "xesam:artist"]
                .iter()
                .any(|k| m[*k] != new[*k])
        };
        let reset =
            changed || repeat || p["PlaybackStatus"] == "Stopped" || p["Metadata"].is_null();
        self.position = pos;
        if old["PlaybackStatus"] == "Playing"
            && elapsed > 0
            && elapsed < 15000
            && !strval(&m["xesam:title"]).is_empty()
        {
            let artist = m["xesam:artist"]
                .as_array()
                .into_iter()
                .flatten()
                .map(strval)
                .collect::<Vec<_>>()
                .join(", ");
            let uri = spotify_uri(strval(&m["xesam:url"])).unwrap_or_default();
            let id = db.transaction(|| {
                let id = match self.session {
                    Some(id) => id,
                    None => {
                        let sql = "INSERT INTO listens(uri,title,artist,album,started,last)
                            VALUES(?,?,?,?,unixepoch()-?5/1000,unixepoch()) RETURNING id";
                        let args = [
                            &uri,
                            strval(&m["xesam:title"]),
                            &artist,
                            strval(&m["xesam:album"]),
                            &elapsed.to_string(),
                        ];
                        let id = num(&db.q(sql, &args)?[0]);
                        for name in m["xesam:artist"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(strval)
                        {
                            if !name.is_empty() {
                                db.q(
                                    "INSERT OR IGNORE INTO artists VALUES(?,?)",
                                    &[&id.to_string(), name],
                                )?;
                            }
                        }
                        id
                    }
                };
                let id_str = id.to_string();
                db.q(
                    "UPDATE listens SET ms=ms+?2,last=unixepoch() WHERE id=?1",
                    &[&id_str, &elapsed.to_string()],
                )?;
                // Split a sample at the hour boundary, including local midnight in Krasnoyarsk.
                let now_ms =
                    num(&db.q("SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)", &[])?[0]);
                let inside = elapsed.min(now_ms % 3_600_000);
                for (hour, part) in [
                    (now_ms / 3_600_000, inside),
                    (now_ms / 3_600_000 - 1, elapsed - inside),
                ] {
                    if part > 0 {
                        let sql = "INSERT INTO slices VALUES(?,?,?)
                            ON CONFLICT(play,hour) DO UPDATE SET ms=ms+excluded.ms";
                        db.q(sql, &[&id_str, &hour.to_string(), &part.to_string()])?;
                    }
                }
                Ok(id)
            })?;
            self.session = Some(id);
        }
        if reset {
            self.session = None
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listening() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let mut counter = Counter::new();
        let t = counter.last;
        let mut p = json!({"PlaybackStatus":"Playing","Metadata":{"xesam:title":"T","xesam:artist":["A"],"mpris:length":100000000},"Position":0});
        for (second, status, pos, seek) in [
            (0, "Playing", 0, false),
            (5, "Playing", 5, false),
            (7, "Playing", 99, true),
            (8, "Paused", 99, false),
            (15, "Playing", 99, false),
            (16, "Playing", 1, false),
            (20, "Paused", 5, false),
        ] {
            p["PlaybackStatus"] = json!(status);
            p["Position"] = json!(pos * 1000000);
            counter
                .update(&db, &p, t + Duration::from_secs(second), seek)
                .unwrap();
        }
        for i in 0..5 {
            let s = db.stats(i).unwrap();
            assert_eq!(s["total"]["ms"], 13000);
            assert_eq!(s["total"]["count"], 2);
            assert_eq!(s["artists"][0]["artist"], "A");
        }
        assert_eq!(db.history().unwrap().as_array().unwrap().len(), 2);
    }
    #[test]
    fn stable_identity_and_collaborators() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let mut counter = Counter::new();
        let t = counter.last;
        let mut p = json!({"PlaybackStatus":"Playing","Metadata":{
            "mpris:trackid":"/one","xesam:title":"T","xesam:artist":["A","B"]}});
        counter.update(&db, &p, t, false).unwrap();
        p["Metadata"]["xesam:title"] = json!("T (remaster)");
        counter
            .update(&db, &p, t + Duration::from_secs(3), false)
            .unwrap();
        counter
            .update(&db, &p, t + Duration::from_secs(6), false)
            .unwrap();
        let stats = db.stats(4).unwrap();
        assert_eq!(stats["total"]["artists"], 2);
        assert_eq!(stats["total"]["count"], 1);
        assert_eq!(stats["total"]["ms"], 6000);
    }
    #[test]
    fn import() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let v = json!({"collection":"Rock","text":"\u{feff}A - B\r\nA - B\ninvalid\nspotify:album:0123456789012345678901\nO'Brien - Выход"});
        assert_eq!(db.edit(&v).unwrap(), 3);
        assert_eq!(db.edit(&v).unwrap(), 0);
        assert_eq!(db.library().unwrap()[0]["artist"], "O'Brien");
    }
}
