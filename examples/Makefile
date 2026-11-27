.DEFAULT_GOAL := help

-include .env
export

COMPOSE := docker compose --file docker-compose.yml
SERVICES := postgres clickhouse redis mongodb elasticsearch kafka rabbitmq
CORE_SERVICES := postgres redis mongodb

BIND_ADDRESS ?= 127.0.0.1
POSTGRES_PORT ?= 5432
POSTGRES_DB ?= shopflow
POSTGRES_USER ?= dbx_admin
POSTGRES_PASSWORD ?= DbxPgAdmin_2026
POSTGRES_APP_USER ?= dbx_app
POSTGRES_APP_PASSWORD ?= DbxPgApp_2026
POSTGRES_READONLY_USER ?= dbx_readonly
POSTGRES_READONLY_PASSWORD ?= DbxPgRead_2026

CLICKHOUSE_HTTP_PORT ?= 8123
CLICKHOUSE_NATIVE_PORT ?= 9000
CLICKHOUSE_DB ?= analytics
CLICKHOUSE_USER ?= dbx_admin
CLICKHOUSE_PASSWORD ?= DbxChAdmin_2026
CLICKHOUSE_READONLY_USER ?= dbx_readonly
CLICKHOUSE_READONLY_PASSWORD ?= DbxChRead_2026

REDIS_PORT ?= 6379
REDIS_PASSWORD ?= DbxRedisAdmin_2026
REDIS_ADMIN_USER ?= dbx_admin
REDIS_READONLY_USER ?= dbx_readonly
REDIS_READONLY_PASSWORD ?= DbxRedisRead_2026

MONGO_PORT ?= 27017
MONGO_INITDB_ROOT_USERNAME ?= dbx_admin
MONGO_INITDB_ROOT_PASSWORD ?= DbxMongoAdmin_2026
MONGO_APP_DB ?= shopflow
MONGO_APP_USER ?= dbx_app
MONGO_APP_PASSWORD ?= DbxMongoApp_2026
MONGO_READONLY_USER ?= dbx_readonly
MONGO_READONLY_PASSWORD ?= DbxMongoRead_2026

ELASTIC_PORT ?= 9200
ELASTIC_USER ?= elastic
ELASTIC_PASSWORD ?= DbxEsAdmin_2026
ELASTIC_READONLY_USER ?= dbx_readonly
ELASTIC_READONLY_PASSWORD ?= DbxEsRead_2026

KAFKA_PORT ?= 9092
KAFKA_ADMIN_USER ?= dbx_admin
KAFKA_ADMIN_PASSWORD ?= DbxKafkaAdmin_2026

RABBITMQ_AMQP_PORT ?= 5672
RABBITMQ_MGMT_PORT ?= 15672
RABBITMQ_DEFAULT_USER ?= dbx_admin
RABBITMQ_DEFAULT_PASS ?= DbxMqAdmin_2026
RABBITMQ_VHOST ?= shopflow

.PHONY: help env config up up-core down stop restart reset ps status logs \
	migrate seed bootstrap verify credentials \
	up-postgres up-clickhouse up-redis up-mongodb up-elasticsearch up-kafka up-rabbitmq \
	migrate-postgres migrate-clickhouse migrate-mongodb migrate-elasticsearch \
	seed-postgres seed-clickhouse seed-redis seed-mongodb seed-elasticsearch seed-kafka seed-rabbitmq \
	logs-postgres logs-clickhouse logs-redis logs-mongodb logs-elasticsearch logs-kafka logs-rabbitmq \
	psql ch-cli redis-cli mongosh kafka-topics rmq-status

help:
	@printf '%s\n' 'DBX Examples Stack — Production-Standard Local Datastores'
	@printf '%s\n' ''
	@printf '%s\n' 'Lifecycle:'
	@printf '  %-26s %s\n' 'make env' 'Create .env from .env.example if missing'
	@printf '  %-26s %s\n' 'make up' 'Start all 7 datastores, run migrations & seed data'
	@printf '  %-26s %s\n' 'make up-core' 'Start lightweight core set (postgres, redis, mongodb) + seed'
	@printf '  %-26s %s\n' 'make up-<service>' 'Start & seed a single datastore (e.g. make up-postgres)'
	@printf '  %-26s %s\n' 'make down' 'Stop & remove containers (keeps persistent volumes)'
	@printf '  %-26s %s\n' 'make restart' 'Restart all running containers'
	@printf '  %-26s %s\n' 'make reset CONFIRM=1' 'Stop containers and WIPE all volumes (fresh state)'
	@printf '  %-26s %s\n' 'make ps' 'Show container status, health, and mapped ports'
	@printf '  %-26s %s\n' 'make config' 'Validate rendered docker-compose.yml'
	@printf '%s\n' ''
	@printf '%s\n' 'Migrations, Seeds & Verification:'
	@printf '  %-26s %s\n' 'make migrate' 'Run versioned schema migrations (PG, CH, Mongo, ES)'
	@printf '  %-26s %s\n' 'make seed' 'Run idempotent seed & topology setup on all 7 datastores'
	@printf '  %-26s %s\n' 'make verify [TARGET=...]' 'Verify health, auth, schemas & seed data (default: all)'
	@printf '  %-26s %s\n' 'make credentials' 'Print DBX connection details & URIs for all datastores'
	@printf '%s\n' ''
	@printf '%s\n' 'Logs & Interactive Shells:'
	@printf '  %-26s %s\n' 'make logs [SERVICE=...]' 'Tail logs for all services or one SERVICE=...'
	@printf '  %-26s %s\n' 'make logs-<service>' 'Tail logs for a specific service (e.g. make logs-kafka)'
	@printf '  %-26s %s\n' 'make psql' 'Open interactive psql shell on PostgreSQL (shopflow)'
	@printf '  %-26s %s\n' 'make ch-cli' 'Open interactive clickhouse-client shell (analytics)'
	@printf '  %-26s %s\n' 'make redis-cli' 'Open interactive authenticated redis-cli shell'
	@printf '  %-26s %s\n' 'make mongosh' 'Open interactive mongosh shell on MongoDB (shopflow)'
	@printf '  %-26s %s\n' 'make kafka-topics' 'List Kafka topics and consumer groups'
	@printf '  %-26s %s\n' 'make rmq-status' 'Show RabbitMQ vhosts, queues, and message counts'

env:
	@if [ ! -f .env ]; then \
		cp .env.example .env; \
		echo "Created .env from .env.example"; \
	else \
		echo ".env already exists (leaving untouched)."; \
	fi

config:
	$(COMPOSE) config --quiet && echo "OK: docker-compose.yml is valid."

# --- Stack Lifecycle ----------------------------------------------------------

up:
	$(COMPOSE) up -d --wait
	@$(MAKE) --no-print-directory seed
	@$(MAKE) --no-print-directory credentials

up-core:
	$(COMPOSE) up -d --wait $(CORE_SERVICES)
	@$(MAKE) --no-print-directory seed-postgres seed-redis seed-mongodb
	@echo "Core stack ready (postgres, redis, mongodb). Run 'make verify TARGET=postgres' etc."

up-postgres:
	$(COMPOSE) up -d --wait postgres
	@$(MAKE) --no-print-directory seed-postgres

up-clickhouse:
	$(COMPOSE) up -d --wait clickhouse
	@$(MAKE) --no-print-directory seed-clickhouse

up-redis:
	$(COMPOSE) up -d --wait redis
	@$(MAKE) --no-print-directory seed-redis

up-mongodb:
	$(COMPOSE) up -d --wait mongodb
	@$(MAKE) --no-print-directory seed-mongodb

up-elasticsearch:
	$(COMPOSE) up -d --wait elasticsearch
	@$(MAKE) --no-print-directory seed-elasticsearch

up-kafka:
	$(COMPOSE) up -d --wait kafka
	@$(MAKE) --no-print-directory seed-kafka

up-rabbitmq:
	$(COMPOSE) up -d --wait rabbitmq
	@$(MAKE) --no-print-directory seed-rabbitmq

down:
	$(COMPOSE) down --remove-orphans

stop:
	$(COMPOSE) stop

restart:
	$(COMPOSE) restart

reset:
	@if [ "$(CONFIRM)" != "1" ]; then \
		echo "Refusing to wipe persistent volumes without CONFIRM=1."; \
		echo "Run: make reset CONFIRM=1"; \
		exit 1; \
	fi
	$(COMPOSE) down --volumes --remove-orphans
	@echo "All example containers and volumes removed."

ps:
	$(COMPOSE) ps

status: ps

logs:
ifdef SERVICE
	$(COMPOSE) logs -f --tail=100 $(SERVICE)
else
	$(COMPOSE) logs -f --tail=50
endif

logs-postgres logs-clickhouse logs-redis logs-mongodb logs-elasticsearch logs-kafka logs-rabbitmq:
	$(COMPOSE) logs -f --tail=100 $(subst logs-,,$@)

# --- Migrations & Seeds -------------------------------------------------------

migrate-postgres:
	$(COMPOSE) exec -T -e APPLY_SEEDS=0 postgres sh /opt/dbx/migrate.sh

migrate-clickhouse:
	$(COMPOSE) exec -T -e APPLY_SEEDS=0 clickhouse sh /opt/dbx/migrate.sh

migrate-mongodb:
	$(COMPOSE) exec -T -e APPLY_SEEDS=0 mongodb sh /opt/dbx/migrate.sh

migrate-elasticsearch:
	$(COMPOSE) exec -T -e APPLY_SEEDS=0 elasticsearch sh /opt/dbx/migrate.sh

migrate: migrate-postgres migrate-clickhouse migrate-mongodb migrate-elasticsearch
	@echo "All schema migrations applied."

seed-postgres:
	$(COMPOSE) exec -T -e APPLY_SEEDS=1 postgres sh /opt/dbx/migrate.sh

seed-clickhouse:
	$(COMPOSE) exec -T -e APPLY_SEEDS=1 clickhouse sh /opt/dbx/migrate.sh

seed-redis:
	$(COMPOSE) exec -T redis sh /opt/dbx/seed.sh

seed-mongodb:
	$(COMPOSE) exec -T -e APPLY_SEEDS=1 mongodb sh /opt/dbx/migrate.sh

seed-elasticsearch:
	$(COMPOSE) exec -T -e APPLY_SEEDS=1 elasticsearch sh /opt/dbx/migrate.sh

seed-kafka:
	$(COMPOSE) exec -T kafka sh /opt/dbx/init.sh

seed-rabbitmq:
	$(COMPOSE) exec -T rabbitmq sh /opt/dbx/init.sh

seed: seed-postgres seed-clickhouse seed-redis seed-mongodb seed-elasticsearch seed-kafka seed-rabbitmq
	@echo "All datastores migrated and seeded."

bootstrap: seed

verify:
	@bash scripts/verify.sh $(if $(TARGET),$(TARGET),all)

# --- Interactive Shells & Quick Inspections -----------------------------------

psql:
	$(COMPOSE) exec postgres psql -U $(POSTGRES_USER) -d $(POSTGRES_DB)

ch-cli:
	$(COMPOSE) exec clickhouse clickhouse-client --user $(CLICKHOUSE_USER) --password $(CLICKHOUSE_PASSWORD) --database $(CLICKHOUSE_DB)

redis-cli:
	$(COMPOSE) exec redis redis-cli -a $(REDIS_PASSWORD) --no-auth-warning

mongosh:
	$(COMPOSE) exec mongodb mongosh "mongodb://$(MONGO_INITDB_ROOT_USERNAME):$(MONGO_INITDB_ROOT_PASSWORD)@127.0.0.1:27017/$(MONGO_APP_DB)?authSource=admin"

kafka-topics:
	@echo "=== Topics ==="
	@$(COMPOSE) exec -T kafka /opt/kafka/bin/kafka-topics.sh --bootstrap-server 127.0.0.1:29092 --command-config /etc/kafka/client.properties --describe
	@echo ""
	@echo "=== Consumer Groups ==="
	@$(COMPOSE) exec -T kafka /opt/kafka/bin/kafka-consumer-groups.sh --bootstrap-server 127.0.0.1:29092 --command-config /etc/kafka/client.properties --all-groups --describe

rmq-status:
	@echo "=== Virtual Hosts ==="
	@$(COMPOSE) exec -T rabbitmq rabbitmqctl list_vhosts name
	@echo ""
	@echo "=== Queues ($(RABBITMQ_VHOST)) ==="
	@$(COMPOSE) exec -T rabbitmq rabbitmqctl list_queues -p $(RABBITMQ_VHOST) name type messages consumers state

# --- Connection Reference -----------------------------------------------------

credentials:
	@printf '\n%s\n' '=============================================================================='
	@printf '%s\n' 'DBX Example Datastore Connection Details (Host: $(BIND_ADDRESS))'
	@printf '%s\n' '=============================================================================='
	@printf '%-15s %-22s %-28s %s\n' 'DATASTORE' 'ENDPOINT' 'ADMIN CREDENTIALS' 'DATABASE / SCOPE'
	@printf '%s\n' '------------------------------------------------------------------------------'
	@printf '%-15s %-22s %-28s %s\n' 'PostgreSQL'    '$(BIND_ADDRESS):$(POSTGRES_PORT)'        '$(POSTGRES_USER) / $(POSTGRES_PASSWORD)'             'db=$(POSTGRES_DB) (core,billing,audit)'
	@printf '%-15s %-22s %-28s %s\n' 'ClickHouse'    '$(BIND_ADDRESS):$(CLICKHOUSE_HTTP_PORT)' '$(CLICKHOUSE_USER) / $(CLICKHOUSE_PASSWORD)'         'db=$(CLICKHOUSE_DB) (HTTP 8123)'
	@printf '%-15s %-22s %-28s %s\n' 'Redis'         '$(BIND_ADDRESS):$(REDIS_PORT)'           '$(REDIS_ADMIN_USER) / $(REDIS_PASSWORD)'             'db=0,1,2 (ACL + default pass)'
	@printf '%-15s %-22s %-28s %s\n' 'MongoDB'       '$(BIND_ADDRESS):$(MONGO_PORT)'           '$(MONGO_INITDB_ROOT_USERNAME) / $(MONGO_INITDB_ROOT_PASSWORD)' 'db=$(MONGO_APP_DB) (authSource=admin)'
	@printf '%-15s %-22s %-28s %s\n' 'Elasticsearch' 'http://$(BIND_ADDRESS):$(ELASTIC_PORT)'  '$(ELASTIC_USER) / $(ELASTIC_PASSWORD)'               'aliases: products, orders, app_logs'
	@printf '%-15s %-22s %-28s %s\n' 'Kafka'         '$(BIND_ADDRESS):$(KAFKA_PORT)'           '$(KAFKA_ADMIN_USER) / $(KAFKA_ADMIN_PASSWORD)'       'SASL_PLAINTEXT / PLAIN'
	@printf '%-15s %-22s %-28s %s\n' 'RabbitMQ'      '$(BIND_ADDRESS):$(RABBITMQ_AMQP_PORT)'   '$(RABBITMQ_DEFAULT_USER) / $(RABBITMQ_DEFAULT_PASS)' 'vhost=$(RABBITMQ_VHOST), mgmt=http://$(BIND_ADDRESS):$(RABBITMQ_MGMT_PORT)'
	@printf '%s\n\n' '=============================================================================='
