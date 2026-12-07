using '../main.bicep'

param location = 'eastus'
param dbLocation = 'centralus'
param environment = 'staging'
param publicDnsZoneName = 'staging.resumematcher.internal'
param lbDnsLabel = 'resumematcher-sau-stg-eus'
param storageAccountName = 'strmresumesstg01'
param keyVaultName = 'kv-rm-stg-eus01'
param postgresServerName = 'psql-rm-stg-cus-01'
param postgresDbName = 'resume_matcher'
param postgresAdminUser = 'rmadmin'
param postgresAdminPassword = readEnvironmentVariable('PG_ADMIN_PASSWORD')
param appKey = readEnvironmentVariable('LARAVEL_APP_KEY')
param sshPublicKey = readEnvironmentVariable('VM_SSH_PUBLIC_KEY')
param deployerPrincipalId = readEnvironmentVariable('AZURE_DEPLOYER_OBJECT_ID')
param alertEmail = 'kswansi2002@gmail.com'
param enableLocks = false
param appVersion = 'staging'
