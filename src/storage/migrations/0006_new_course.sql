-- Date facultative à laquelle le cours doit être su. Elle ne planifie rien.
ALTER TABLE courses ADD COLUMN deadline TEXT CHECK(deadline IS NULL OR date(deadline) IS deadline);

-- Saisies abouties : rejouer une clé rend le même cours et le même J0.
CREATE TABLE course_requests (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL CHECK(length(request_key) > 0),
    course_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, course_id) REFERENCES courses(profile_id, id),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id)
);
