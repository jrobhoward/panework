-- Values of all tags for a time range, one for each second. $1 is its start and $2 its end, in seconds since 1970.
INSERT INTO historian.value (tag_id, time, value)
SELECT tag.id, to_timestamp(second), CASE
    -- The sensor fails for a while, about every second day.
    WHEN tag.name LIKE '%/Humidity' AND second % 180000 < 2400 THEN NULL
    -- A pump runs for two hours out of three.
    WHEN tag.unit = 'rpm' THEN CASE WHEN (second + 1800 * tag.id) % 10800 < 7200 THEN round((1450 + noise * 30)::numeric, 1) ELSE 0 END
    -- A tank is filled in three hours and emptied in six.
    WHEN tag.name LIKE '%/Level' THEN round((20 + 70 * least(
        ((second + 5000 * tag.id) % 32400) / 10800.0,
        (32400 - (second + 5000 * tag.id) % 32400) / 21600.0
    ))::numeric, 2)
    ELSE round((50 + 10 * sin(second / 13750.0 + tag.id) + 6 * sin(second / 1700.0 * (1 + tag.id % 3)) + noise * 2)::numeric, 2)
END
FROM historian.tag
CROSS JOIN generate_series($1::bigint, $2::bigint - 1) AS second
CROSS JOIN LATERAL (SELECT random() - 0.5 + 0 * second AS noise) AS chance
WHERE tag.name LIKE 'Trial/%'
