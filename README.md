<p align="center"><a href="https://laravel.com" target="_blank"><img src="https://raw.githubusercontent.com/laravel/art/master/logo-lockup/5%20SVG/2%20CMYK/1%20Full%20Color/laravel-logolockup-cmyk-red.svg" width="400" alt="Laravel Logo"></a></p>

## About Laravel

Laravel for Rust is a full-stack web framework built for ambitious applications. We believe building software should be a productive, rewarding experience from day one. Laravel gives you everything you need out of the box by handling the foundational pieces of modern web development, such as:

- [Simple, fast routing engine](https://laravel.com/rust/docs/routing).
- Modern frontends in React or Vue with [Inertia](https://laravel.com/rust/docs/inertia).
- Expressive [request validation](https://laravel.com/rust/docs/validation).
- Multiple back-ends for [session](https://laravel.com/rust/docs/session) and [cache](https://laravel.com/rust/docs/cache) storage.
- Expressive, intuitive [database ORM](https://laravel.com/rust/docs/models).
- Database agnostic [schema migrations](https://laravel.com/rust/docs/migrations).
- [Robust background job processing](https://laravel.com/rust/docs/queues).
- [Concurrent task management](https://laravel.com/rust/docs/tasks).
- [Durable, fault-tolerant workflows](https://laravel.com/rust/docs/workflows).
- [Real-time event broadcasting](https://laravel.com/rust/docs/broadcasting).

Laravel is accessible, powerful, and provides tools required for large, robust applications.

## Learning Laravel

Laravel for Rust has extensive and thorough [documentation](https://laravel.com/rust/docs), making it a breeze to get started with the framework. If you're new to Laravel for Rust, start with the [installation guide](https://laravel.com/rust/docs/installation).

## Local development services

Start PostgreSQL, Redis, Mailpit, and Selenium with Docker Compose:

```sh
docker compose up -d
```

This starts the supporting services; run the application on the host as usual. PostgreSQL and Redis are available on `127.0.0.1:5432` and `127.0.0.1:6379`, matching the local `.env` defaults. Mailpit's SMTP server is at `127.0.0.1:1025` and its inbox at [http://127.0.0.1:8025](http://127.0.0.1:8025). Selenium WebDriver is at `http://127.0.0.1:4444`.

To deliver application emails to Mailpit, configure the local mail settings to use SMTP at `127.0.0.1:1025`; the current `MAIL_MAILER=log` setting writes messages to the log instead.

Stop the services with `docker compose down`. Database and Redis data are retained in Docker volumes.

## Local WebSockets

The app is configured to broadcast through Reverb. Start the app, queue worker, and Vite with `npm run dev`, then start Reverb in another terminal:

```sh
cargo run -- reverb:start
```

Reverb listens on port `8080`. The local credentials in `.env` must match each other; use unique credentials outside local development. The browser uses Laravel Echo and only receives the public app key, not the secret.

## Code of Conduct

In order to ensure that the Laravel community is welcoming to all, please review and abide by the [Code of Conduct](https://laravel.com/docs/contributions#code-of-conduct).

## Security Vulnerabilities

Please review [our security policy](https://github.com/laravel/rust/security/policy) on how to report security vulnerabilities.

## License

Laravel for Rust is open-sourced software licensed under the [MIT license](https://opensource.org/licenses/MIT).
