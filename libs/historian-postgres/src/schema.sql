-- The tables of the data historian. For Postgres 14 and later.

CREATE SCHEMA historian;

CREATE TABLE historian.tag (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- A path with `/` between the parts, such as `Plant/Boiler/Temperature`.
    name text NOT NULL UNIQUE,
    unit text NOT NULL DEFAULT '',
    description text NOT NULL DEFAULT ''
);

CREATE TABLE historian.value (
    tag_id integer NOT NULL REFERENCES historian.tag,
    time timestamptz NOT NULL CHECK (isfinite(time)),
    -- NULL says that nothing could be measured. NaN counts as larger than infinity, so it is not possible either.
    value double precision CHECK (value > '-Infinity' AND value < 'Infinity'),
    -- With the value in the index, a chart is drawn without looking at the table itself.
    PRIMARY KEY (tag_id, time) INCLUDE (value)
);

-- The lowest and the highest value of each minute in UTC, for long time ranges. The triggers below keep it up to date.
CREATE TABLE historian.value_minute (
    tag_id integer NOT NULL,
    minute timestamptz NOT NULL,
    -- NULL if nothing could be measured in the whole minute.
    low double precision,
    high double precision,
    PRIMARY KEY (tag_id, minute) INCLUDE (low, high)
);

CREATE FUNCTION historian.add_to_minutes() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO historian.value_minute AS known (tag_id, minute, low, high)
        SELECT tag_id, date_bin('1 minute', time, 'epoch') AS start, min(value), max(value)
        FROM added
        GROUP BY tag_id, start
        -- Always in the same order, so that two writers can't wait for each other.
        ORDER BY tag_id, start
    ON CONFLICT (tag_id, minute) DO UPDATE
        -- These ignore NULL.
        SET low = least(known.low, excluded.low), high = greatest(known.high, excluded.high)
        -- Most new values are between the two.
        WHERE (least(known.low, excluded.low), greatest(known.high, excluded.high))
            IS DISTINCT FROM (known.low, known.high);
    RETURN NULL;
END
$$;

CREATE FUNCTION historian.renew_minutes() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM historian.value_minute AS known
        USING (SELECT DISTINCT tag_id, date_bin('1 minute', time, 'epoch') AS start FROM removed) AS changed
        WHERE known.tag_id = changed.tag_id AND known.minute = changed.start;
    INSERT INTO historian.value_minute (tag_id, minute, low, high)
        SELECT changed.tag_id, changed.start, min(value.value), max(value.value)
        FROM (SELECT DISTINCT tag_id, date_bin('1 minute', time, 'epoch') AS start FROM removed) AS changed
        JOIN historian.value ON value.tag_id = changed.tag_id
            AND value.time >= changed.start AND value.time < changed.start + interval '1 minute'
        GROUP BY changed.tag_id, changed.start;
    RETURN NULL;
END
$$;

CREATE FUNCTION historian.empty_minutes() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    TRUNCATE historian.value_minute;
    RETURN NULL;
END
$$;

CREATE TRIGGER after_insert AFTER INSERT ON historian.value
    REFERENCING NEW TABLE AS added
    FOR EACH STATEMENT EXECUTE FUNCTION historian.add_to_minutes();
CREATE TRIGGER after_delete AFTER DELETE ON historian.value
    REFERENCING OLD TABLE AS removed
    FOR EACH STATEMENT EXECUTE FUNCTION historian.renew_minutes();
-- Triggers for the same event run in the order of their names.
CREATE TRIGGER after_update_1 AFTER UPDATE ON historian.value
    REFERENCING OLD TABLE AS removed
    FOR EACH STATEMENT EXECUTE FUNCTION historian.renew_minutes();
CREATE TRIGGER after_update_2 AFTER UPDATE ON historian.value
    REFERENCING NEW TABLE AS added
    FOR EACH STATEMENT EXECUTE FUNCTION historian.add_to_minutes();
CREATE TRIGGER after_truncate AFTER TRUNCATE ON historian.value
    FOR EACH STATEMENT EXECUTE FUNCTION historian.empty_minutes();
