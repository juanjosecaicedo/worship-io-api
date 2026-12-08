# Worship.io API

API para la gestión de grupos de alabanza: repertorio con letras y acordes, eventos (incluidos los recurrentes), setlists con vocalistas y tonos, asistencia, recordatorios, notificaciones push y suscripciones.

Construida con [Laravel for Rust](https://laravel.com/rust/docs) 0.2 sobre PostgreSQL. Es la reescritura de la versión en Laravel PHP (rama `master`).

## Puesta en marcha

```sh
docker compose up -d                 # PostgreSQL, Redis, Mailpit
cp .env.example .env
cargo run -- key:generate
cargo run -- migrate:fresh --seed    # crea el esquema, los planes y un usuario de prueba
cargo run -- serve                   # http://localhost:8000/api/v1
```

En otra terminal, corre el worker de colas y el scheduler (los recordatorios se revisan cada minuto):

```sh
cargo run -- queue:work --queue=default,notifications,reminders
cargo run -- schedule:work
```

Pruebas: `cargo test` (necesita PostgreSQL; cada test usa su propia copia de la base).

## Configuración

| Variable | Para qué |
| --- | --- |
| `API_TOKEN_DAYS` | Días de vigencia de un token de dispositivo (90 por defecto) |
| `GOOGLE_CLIENT_IDS` | IDs de cliente OAuth de Google (Android, iOS, web) separados por coma, para `POST /auth/google` |
| `FCM_PROJECT_ID`, `FCM_CLIENT_EMAIL`, `FCM_PRIVATE_KEY` | Cuenta de servicio de Firebase para push (API HTTP v1). Sin ellas, los push se omiten |
| `STRIPE_WEBHOOK_SECRET` | Secreto de firma del webhook de Stripe (`whsec_...`) |

## Convenciones de la API

- Todas las rutas van bajo `/api/v1`. Las protegidas usan `Authorization: Bearer {token}`.
- Respuestas: `{ "message"?, "data" }`. Las listas paginadas agregan `meta: { current_page, last_page, per_page, total }`.
- Errores de validación: `422` con `{ message, errors: { campo: [...] } }`.
- Idioma de los mensajes según `Accept-Language` (`es` por defecto, o `en`).
- Fechas: los eventos usan hora local del grupo sin zona (`2026-12-13T09:00:00`), interpretada en `groups.timezone`. Las marcas de auditoría (`created_at`, `read_at`, ...) van en UTC (RFC 3339).
- Un recurso de otro grupo responde `404`, no `403`, para no revelar que existe.

## Rutas

### Públicas

| Método | Ruta | |
| --- | --- | --- |
| POST | `/auth/register` | Registro; devuelve `token` |
| POST | `/auth/login` | Login por correo; un token por `device_name` |
| POST | `/auth/google` | Login con `id_token` de Google |
| POST | `/auth/forgot-password` | Envía un código de 6 dígitos por correo |
| POST | `/auth/verify-code` | Verifica el código (máximo 5 intentos, 60 minutos) |
| POST | `/auth/reset-password` | Cambia la contraseña y cierra todas las sesiones |
| GET | `/plans` | Planes de suscripción con sus características |
| POST | `/webhooks/stripe` | Webhook firmado de Stripe |

### Cuenta

| Método | Ruta | |
| --- | --- | --- |
| POST | `/auth/logout` | Revoca el token actual |
| GET | `/auth/me` | Usuario, perfil vocal, preferencias y grupos |
| PATCH | `/user/profile` | Nombre, correo, usuario, teléfono, avatar |
| PATCH | `/user/vocal-profile` | Tipo de voz, tono cómodo, rango |
| PUT | `/user/device` | Registra (o borra) el `fcm_token` del dispositivo |
| DELETE | `/user` | Desactiva la cuenta |
| GET | `/users/search?q=` | Busca usuarios para agregarlos a un grupo |
| GET, PATCH | `/user/preferences` | Preferencias agrupadas; actualiza una |
| GET | `/user/preferences/defaults` | Valores por defecto |
| PATCH | `/user/preferences/bulk` | Actualiza varias |
| DELETE | `/user/preferences/{key}`, `/user/preferences/reset-all` | Restablece |
| GET | `/notifications?unread=1` | Bandeja, con `meta.unread_count` |
| PATCH | `/notifications/{id}/read` | Marca como leída |
| POST | `/notifications/mark-all-read` | |
| DELETE | `/notifications/{id}`, `/notifications/read` | |

### Grupos y repertorio

| Método | Ruta | |
| --- | --- | --- |
| GET, POST | `/groups` | Mis grupos / crear (el creador queda como admin) |
| GET, PATCH, DELETE | `/groups/{group}` | |
| GET, POST | `/groups/{group}/members` | |
| PATCH, DELETE | `/groups/{group}/members/{member}` | |
| GET, POST | `/songs/global` | Catálogo global (`search`, `key`, `genre`, `tag`, `per_page`) |
| GET, PATCH, DELETE | `/songs/global/{song}` | Solo el creador edita |
| POST | `/songs/global/{song}/sections` (+ `/reorder`) | |
| PATCH, DELETE | `/songs/global/{song}/sections/{section}` | |
| GET, POST | `/groups/{group}/songs` | Repertorio del grupo |
| POST | `/groups/{group}/songs/fork/{global_song}` | Copia una canción global con sus secciones |
| GET, PATCH, DELETE | `/groups/{group}/songs/{song}` | Incluye `my_key` y mis notas |
| POST | `/groups/{group}/songs/{song}/sections` (+ `/reorder`) | |
| PATCH, DELETE | `/groups/{group}/songs/{song}/sections/{section}` | |
| GET, POST | `/groups/{group}/songs/{song}/notes` | Notas personales |
| PATCH, DELETE | `/groups/{group}/songs/{song}/notes/{note}` | |
| GET, POST, DELETE | `/groups/{group}/songs/{song}/my-key` | Tono preferido del vocalista |

### Eventos

| Método | Ruta | |
| --- | --- | --- |
| GET | `/groups/{group}/events` | `from`, `to`, `month`, `year`, `upcoming`, `past`, `type`, `status`; expande las recurrencias |
| POST | `/groups/{group}/events` | Convoca a todos los miembros activos |
| POST | `/groups/{group}/events/recurring` | Diario, semanal o mensual, con intervalo, fin o límite |
| GET, PATCH, DELETE | `/groups/{group}/events/{event}` | `DELETE` cancela, no borra |
| POST, PATCH | `/groups/{group}/events/recurrences/{recurrence}/occurrences/{date}` | Materializa o edita (`scope`: `this`, `this_and_following`, `all`) |
| POST | `/groups/{group}/events/{event}/roles` | |
| PATCH, DELETE | `/groups/{group}/events/{event}/roles/{role}` | |
| GET | `/groups/{group}/events/{event}/attendees` | Agrupados por estado |
| POST | `/groups/{group}/events/{event}/attendees/respond` | El miembro confirma o declina |
| POST | `/groups/{group}/events/{event}/attendees/mark` | El líder registra quién asistió |
| GET, POST | `/groups/{group}/events/{event}/reminders` | |
| DELETE | `/groups/{group}/events/{event}/reminders/{reminder}` | |
| GET, POST | `/groups/{group}/events/{event}/setlists` | |
| GET, PATCH, DELETE | `/groups/{group}/events/{event}/setlists/{setlist}` | Incluye `total_duration` |
| POST | `.../setlists/{setlist}/songs` (+ `/reorder`) | |
| PATCH, DELETE | `.../setlists/{setlist}/songs/{song}` | |
| POST | `.../setlists/{setlist}/songs/{song}/vocalists` | Toma el tono preferido del vocalista si no se indica |
| PATCH, DELETE | `.../setlists/{setlist}/songs/{song}/vocalists/{vocalist}` | |

### Suscripción

| Método | Ruta | |
| --- | --- | --- |
| GET, POST | `/subscription` | |
| PATCH | `/subscription/change-plan` | |
| DELETE | `/subscription/cancel` | Sigue activa hasta el fin del período pagado |
| GET | `/invoices`, `/invoices/{invoice}` | |

## Estructura

```
src/
  models/        modelos por dominio, con sus enums y la política de grupos
  http/
    guards.rs    tokens de la app móvil (hash SHA-256, uno por dispositivo)
    handlers/    un módulo por recurso, anidados como las rutas
    json.rs      sobre de respuesta { message, data, meta }
  actions/       eventos, recurrencias, recordatorios, notificaciones, suscripciones
  jobs/          push por FCM y envío de recordatorios
  listeners/     notificaciones que siguen a cambios de modelos
  services/      Google Sign-In y FCM
  lang.rs        mensajes en español e inglés (lang/*.json)
database/
  migrations/    un esquema por dominio
  seeders/       planes y usuario de prueba
tests/           pruebas de integración por dominio
```
