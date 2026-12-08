targetScope = 'resourceGroup'

@description('Primary compute/network/security region where Standard_B2pts_v2 has active quota.')
param location string = 'eastus'

@description('PostgreSQL Flexible Server region connected via VNet peering (eastus blocks Postgres provisioning).')
param dbLocation string = 'centralus'

@description('Environment name (prod or staging).')
@allowed(['prod', 'staging'])
param environment string = 'prod'

@description('Public DNS zone name created in Azure DNS (NET-5).')
param publicDnsZoneName string = 'resumematcher.internal'

@description('Load balancer public DNS prefix (<label>.<location>.cloudapp.azure.com).')
param lbDnsLabel string

@description('Globally unique Storage Account name (lowercase alphanumeric, 3-24 chars).')
param storageAccountName string

@description('Globally unique Key Vault name (3-24 chars).')
param keyVaultName string

@description('Globally unique PostgreSQL Flexible Server name.')
param postgresServerName string

@description('PostgreSQL Flexible Server SKU.')
param postgresSkuName string = 'Standard_B1ms'

@description('PostgreSQL Flexible Server tier.')
param postgresTier string = 'Burstable'

@description('PostgreSQL geo-redundant backup setting (Enabled or Disabled).')
param postgresGeoBackup string = 'Disabled'

@description('PostgreSQL application database name.')
param postgresDbName string = 'resume_matcher'

@description('PostgreSQL admin username.')
param postgresAdminUser string = 'rmadmin'

@secure()
@description('PostgreSQL admin password.')
param postgresAdminPassword string

@secure()
@description('Laravel APP_KEY (base64:... or 32-byte key).')
param appKey string

@secure()
@description('Optional OpenAI API key; leave empty and set via Key Vault post-deploy.')
param openaiApiKey string = ''

@description('SSH public key injected into App VMs.')
param sshPublicKey string

@description('Entra Object ID of principal granted Key Vault Secrets Officer + Storage Blob Contributor.')
param deployerPrincipalId string = ''

@description('Optional IPv4 addresses/CIDRs allowed through Storage firewall (e.g., CI/deployer IP).')
param allowedStorageIps array = []

@description('Email address for Azure Monitor metric alerts.')
param alertEmail string = 'kswansi2002@gmail.com'

@description('Deploy CanNotDelete management locks on DB, Key Vault, and Storage (SEC-8).')
param enableLocks bool = false

@description('Application version tag reported by /api/version (AUT-7).')
param appVersion string = 'init'

@description('Set false when updating existing VMs whose immutable osProfile.customData was written on initial creation.')
param includeCustomData bool = true

var commonTags = {
  Project: 'resume-matcher'
  Environment: environment
  Owner: 'kswansi2002'
  CostCenter: 'cptr445-capstone'
  ManagedBy: 'bicep'
}

var privateDnsZoneName = 'pdz-rm-pg-${environment}.postgres.database.azure.com'
var publicUrl = 'https://${lbDnsLabel}.${location}.cloudapp.azure.com'
var dbFqdn = '${postgresServerName}.postgres.database.azure.com'
var dbConnectionUrl = 'postgres://${postgresAdminUser}:${uriComponent(postgresAdminPassword)}@${dbFqdn}:5432/${postgresDbName}?sslmode=require'

module network 'modules/network.bicep' = {
  name: 'mod-network-${environment}'
  params: {
    location: location
    dbLocation: dbLocation
    environment: environment
    publicDnsZoneName: publicDnsZoneName
    privateDnsZoneName: privateDnsZoneName
    lbDnsLabel: lbDnsLabel
    tags: commonTags
  }
}

module security 'modules/security.bicep' = {
  name: 'mod-security-${environment}'
  params: {
    location: location
    environment: environment
    keyVaultName: keyVaultName
    appSubnetId: network.outputs.appSubnetId
    deployerPrincipalId: deployerPrincipalId
    enableLocks: enableLocks
    tags: commonTags
    appKey: appKey
    dbUrl: dbConnectionUrl
    openaiApiKey: openaiApiKey
  }
}

module storage 'modules/storage.bicep' = {
  name: 'mod-storage-${environment}'
  params: {
    location: location
    storageAccountName: storageAccountName
    appSubnetId: network.outputs.appSubnetId
    identityPrincipalId: security.outputs.identityPrincipalId
    deployerPrincipalId: deployerPrincipalId
    allowedIpAddresses: allowedStorageIps
    enableLocks: enableLocks
    tags: commonTags
  }
}

module postgres 'modules/postgres.bicep' = {
  name: 'mod-postgres-${environment}'
  params: {
    dbLocation: dbLocation
    serverName: postgresServerName
    dbName: postgresDbName
    skuName: postgresSkuName
    tier: postgresTier
    geoRedundantBackup: postgresGeoBackup
    administratorLogin: postgresAdminUser
    administratorLoginPassword: postgresAdminPassword
    dbSubnetId: network.outputs.dbSubnetId
    privateDnsZoneId: network.outputs.privateDnsZoneId
    enableLocks: enableLocks
    tags: commonTags
  }
}

module compute 'modules/compute.bicep' = {
  name: 'mod-compute-${environment}'
  params: {
    location: location
    environment: environment
    sshPublicKey: sshPublicKey
    appSubnetId: network.outputs.appSubnetId
    lbBackendPoolId: network.outputs.lbBackendPoolId
    identityId: security.outputs.identityId
    identityClientId: security.outputs.identityClientId
    keyVaultName: security.outputs.keyVaultName
    storageAccountName: storage.outputs.storageAccountName
    appUrl: publicUrl
    appVersion: appVersion
    includeCustomData: includeCustomData
    tags: commonTags
  }
}

module monitoring 'modules/monitoring.bicep' = {
  name: 'mod-monitoring-${environment}'
  params: {
    location: location
    environment: environment
    alertEmail: alertEmail
    vmIds: compute.outputs.vmIds
    lbId: network.outputs.lbId
    postgresServerId: postgres.outputs.serverId
    keyVaultId: security.outputs.keyVaultId
    storageAccountId: storage.outputs.storageAccountId
    tags: commonTags
  }
}

module backup 'modules/backup.bicep' = {
  name: 'mod-backup-${environment}'
  params: {
    location: location
    environment: environment
    tags: commonTags
  }
}

module policy 'modules/policy.bicep' = {
  name: 'mod-policy-${environment}'
  params: {
    environment: environment
  }
}

output publicIp string = network.outputs.publicIpAddress
output publicFqdn string = network.outputs.publicFqdn
output publicUrl string = publicUrl
output vmNames array = compute.outputs.vmNames
output vmPrivateIps array = compute.outputs.vmPrivateIps
output keyVaultName string = security.outputs.keyVaultName
output storageAccountName string = storage.outputs.storageAccountName
output postgresFqdn string = postgres.outputs.serverFqdn
output identityClientId string = security.outputs.identityClientId
