// @generated automatically by Diesel CLI.

diesel::table! {
    job (id) {
        id -> Text,
        name -> Text,
        status -> Text,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}
