// @generated automatically by Diesel CLI.

diesel::table! {
    cabinet (id) {
        id -> Text,
        job_id -> Text,
        room_id -> Text,
        template_ref -> Text,
        spec -> Text,
    }
}

diesel::table! {
    job (id) {
        id -> Text,
        name -> Text,
        status -> Text,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

diesel::table! {
    opening (id) {
        id -> Text,
        cabinet_id -> Text,
        position -> Text,
        spec -> Text,
    }
}

diesel::table! {
    room (id) {
        id -> Text,
        job_id -> Text,
        name -> Text,
    }
}

diesel::joinable!(cabinet -> job (job_id));
diesel::joinable!(opening -> cabinet (cabinet_id));
diesel::joinable!(room -> job (job_id));

diesel::allow_tables_to_appear_in_same_query!(cabinet, job, opening, room,);
