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
- Formato [JSON:API](https://jsonapi.org) (`Content-Type: application/vnd.api+json`):
  - cada recurso es `{ type, id, attributes, relationships }`, con `id` como string;
  - los recursos relacionados aparecen una sola vez en `included`;
  - los mensajes van en `meta.message` y el token de sesión en `meta.token`;
  - las listas paginadas traen `meta.page: { current, last, per_page, total }` y `links: { first, prev, next, last }`.
- Errores: `{ errors: [{ status, title, detail, source: { pointer: "/data/attributes/campo" } }] }`. Validación responde `422`.
- Los cuerpos de las peticiones son JSON plano (`{ "title": "..." }`), no documentos JSON:API.
- Reordenar: `PUT .../order` con `{ "order": [{ "id": 1, "position": 0 }] }`.
- Rutas poco profundas: un recurso con id propio se edita en su ruta corta (`/songs/{id}`, `/roles/{id}`), no anidado bajo el grupo.
- Idioma de los mensajes según `Accept-Language` (`es` por defecto, o `en`).
- Fechas: los eventos usan hora local del grupo sin zona (`2026-12-13T09:00:00`), interpretada en `groups.timezone`. Las marcas de auditoría (`created_at`, `read_at`, ...) van en UTC (RFC 3339).
- Un recurso de otro grupo responde `404`, no `403`, para no revelar que existe.

## Rutas

### Públicas

| Método | Ruta | |
| --- | --- | --- |
| POST | `/auth/register` | Registro; token en `meta.token` |
| POST | `/auth/login` | Login por correo; un token por `device_name` |
| POST | `/auth/google` | Login con `id_token` de Google |
| POST | `/auth/password-resets` | Envía un código de 6 dígitos por correo |
| POST | `/auth/password-resets/verification` | Verifica el código (máximo 5 intentos, 60 minutos) |
| PUT | `/auth/password-resets` | Cambia la contraseña y cierra todas las sesiones |
| GET | `/plans`, `/plans/{slug}` | Planes de suscripción |
| POST | `/webhooks/stripe`, `/webhooks/mercadopago`, `/webhooks/paypal` | Webhooks de pago |

### Cuenta

| Método | Ruta | |
| --- | --- | --- |
| DELETE | `/auth/session` | Revoca el token actual |
| GET, PATCH, DELETE | `/me` | Perfil (con `meta.groups` y `meta.preferences`); `DELETE` desactiva la cuenta |
| PUT | `/me/vocal-profile` | Tipo de voz, tono cómodo, rango |
| PUT | `/me/device` | Registra (o borra) el `fcm_token` |
| GET, PATCH, DELETE | `/me/preferences` | Un solo recurso; `PATCH` con `{ preferences: { clave: valor } }`; `DELETE` restablece todo |
| DELETE | `/me/preferences/{key}` | Restablece una |
| GET, POST, PATCH, DELETE | `/me/subscription` | Suscribirse, cambiar de plan, cancelar (sigue activa hasta fin de período) |
| GET | `/me/invoices`, `/me/invoices/{invoice}` | |
| GET | `/notifications?unread=1` | Bandeja, con `meta.unread_count` |
| PATCH, DELETE | `/notifications/{id}` | `PATCH` con `{ read: true }` |
| PUT, DELETE | `/notifications/read` | Marca todas como leídas / borra las leídas |
| GET | `/users?q=` | Busca usuarios para agregarlos a un grupo |

### Grupos y repertorio

| Método | Ruta | |
| --- | --- | --- |
| GET, POST | `/groups` | Mis grupos / crear (el creador queda como admin) |
| GET, PATCH, DELETE | `/groups/{group}` | |
| GET, POST | `/groups/{group}/members` | |
| PATCH, DELETE | `/members/{member}` | |
| GET, POST | `/catalog/songs` | Catálogo global (`search`, `key`, `genre`, `tag`, `per_page`) |
| GET, PATCH, DELETE | `/catalog/songs/{song}` | Solo el creador edita |
| POST | `/catalog/songs/{song}/sections` | |
| PUT | `/catalog/songs/{song}/sections/order` | |
| PATCH, DELETE | `/catalog/sections/{section}` | |
| GET, POST | `/groups/{group}/songs` | Repertorio; `POST` con `global_song_id` copia una canción del catálogo |
| GET, PATCH, DELETE | `/songs/{song}` | Incluye `is_forked` y `my_key` |
| POST | `/songs/{song}/sections` | |
| PUT | `/songs/{song}/sections/order` | |
| GET, PUT | `/songs/{song}/arrangement` | Estructura: `{ items: [{ section_id, repeat }] }`; una sección puede repetirse en varios puntos |
| PATCH, DELETE | `/sections/{section}` | |
| GET, POST | `/songs/{song}/notes` | Notas personales |
| PATCH, DELETE | `/notes/{note}` | |
| GET, PUT, DELETE | `/songs/{song}/my-key` | Tono preferido del vocalista |

### Eventos

| Método | Ruta | |
| --- | --- | --- |
| GET | `/groups/{group}/events` | `from`, `to`, `month`, `year`, `upcoming`, `past`, `type`, `status`; expande recurrencias (`meta.range`) |
| POST | `/groups/{group}/events` | Convoca a todos los miembros activos |
| POST | `/groups/{group}/recurring-events` | Diario, semanal o mensual, con intervalo, fin o límite |
| GET, PATCH, DELETE | `/events/{event}` | `DELETE` cancela, no borra |
| POST, PATCH | `/recurrences/{recurrence}/occurrences/{date}` | Materializa o edita (`scope`: `this`, `this_and_following`, `all`) |
| POST | `/events/{event}/roles` | |
| PATCH, DELETE | `/roles/{role}` | |
| GET, PUT | `/events/{event}/attendees` | Lista con `meta.counts`; `PUT` el líder registra asistencia |
| GET, PUT | `/events/{event}/attendance` | Mi respuesta (`confirmed` o `declined`) |
| GET, POST | `/events/{event}/reminders` | Con `meta.presets` |
| DELETE | `/reminders/{reminder}` | |
| GET, POST | `/events/{event}/setlists` | |
| GET, PATCH, DELETE | `/setlists/{setlist}` | Incluye `total_duration` |
| POST | `/setlists/{setlist}/songs` | |
| PUT | `/setlists/{setlist}/songs/order` | |
| PATCH, DELETE | `/setlist-songs/{id}` | Incluye `effective_key` |
| POST | `/setlist-songs/{id}/vocalists` | Toma el tono preferido del vocalista si no se indica |
| PATCH, DELETE | `/vocalists/{vocalist}` | |

### Chat

Cualquier miembro activo del grupo puede leer y escribir en el chat general y en los de sus eventos.

| Método | Ruta | |
| --- | --- | --- |
| GET | `/groups/{group}/conversations` | General primero, luego los eventos; `unread_count`, `last_message`, `is_muted` y `meta.unread_total` |
| GET | `/events/{event}/conversation` | El chat del evento; se crea la primera vez que se abre |
| GET | `/conversations/{conversation}` | |
| GET | `/conversations/{conversation}/messages` | 30 más recientes; `?before={id}` para el historial, `?after={id}` al reconectar; `meta.has_more` |
| POST | `/conversations/{conversation}/messages` | `{ body?, reply_to_id?, attachment?: { type: song\|setlist\|event, id }, client_id? }`; un mismo `client_id` no duplica; 30 por minuto |
| PATCH, DELETE | `/messages/{message}` | El autor edita; el autor o un líder borra para todos |
| POST | `/messages/{message}/reactions` | `{ emoji }` |
| DELETE | `/messages/{message}/reactions/{emoji}` | |
| PUT | `/conversations/{conversation}/read` | `{ message_id }`: hasta dónde leí |
| PATCH | `/conversations/{conversation}/membership` | `{ muted }` |

#### Tiempo real (Reverb)

`laravel reverb:start` levanta el servidor WebSocket con las variables `REVERB_*` de `.env` y `BROADCAST_CONNECTION=reverb`. La app se conecta con el protocolo de Pusher (`dart_pusher_channels`) y autoriza cada canal en `POST /api/v1/broadcasting/auth` con su token Bearer, enviando `{ socket_id, channel_name }`.

| Canal | Quién entra | Eventos |
| --- | --- | --- |
| `private-conversations.{id}` | Miembros activos del grupo | `message.sent` y `message.updated` (`{ message }`, documento JSON:API), `message.reacted` (`{ message_id, reactions }`) |
| `presence-chat.{id}` | Miembros activos del grupo | Quién está en línea; "escribiendo…" viaja como whisper del cliente (`client-typing`) |
| `private-users.{id}` | Solo ese usuario | `conversation.updated` (`{ conversation_id }`): refrescar esa fila de la lista y el contador de no leídos |

Quien envía una petición con `X-Socket-ID` no recibe su propio evento; sus otros dispositivos sí, y casan la copia optimista por `client_id`. En los eventos, las reacciones traen `user_ids` en vez de `mine`, para que cada cliente lo calcule.

#### Notificaciones e historial

- **Push por FCM** de cada mensaje nuevo, en la cola `notifications` (`type: chat_message`, con `conversation_id`, `message_id` y `group_id`). La reciben:
  - en el chat general, todo el grupo;
  - en el chat de un evento, los convocados y quien ya escribió ahí.
- **Quién no la recibe:** el autor, quien silenció ese chat (`PATCH /membership`) y quien apagó `notifications_chat` en sus preferencias (`notifications.chat`).
- **Historial:** se guarda según la característica `chat_history_months` del plan: `12` en Gratis e `unlimited` en los de pago. Un grupo sin plan de pago guarda 12 meses.
  - La tarea `prune-chat-history` borra cada noche a las 03:30 lo que pase de ese límite.
  - `GET /groups/{group}/conversations` lo informa en `meta.history_months` (`null` = para siempre), para que la app muestre el aviso.

### Edición colaborativa de canciones

Quien abre una canción entra al canal de presencia `presence-songs.{id}`, autorizado para los miembros del grupo. Cada miembro trae `{ id, name, can_edit }`.

- **Cambios guardados:** cada cambio llega a los demás como `song.changed`:
  - `change` dice qué cambió: `song`, `section`, `section_deleted`, `sections_order` o `arrangement`;
  - el evento también trae `section_id`, `by: { id, name }` y en `data` el documento JSON:API de lo que cambió;
  - quien guarda no lo recibe si envía `X-Socket-ID`.
- **Dónde está cada quien:** lo dicen los clientes con el whisper `client-focus`, `{ section_id, line, editing }`, sin pasar por la API.
- **Conflictos:** cada sección tiene `revision`. `PATCH /sections/{id}` con `revision` rechaza con `409` un guardado hecho sobre una versión vieja, para que nadie pise sin querer el cambio de otro. Sin `revision`, gana el último que guarda.

## Estructura

```
src/
  models/        modelos por dominio, con sus enums y la política de grupos
  http/
    guards.rs    tokens de la app móvil (hash SHA-256, uno por dispositivo)
    handlers/    un módulo plano por recurso o sub-recurso
    json_api.rs  documentos y errores JSON:API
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
