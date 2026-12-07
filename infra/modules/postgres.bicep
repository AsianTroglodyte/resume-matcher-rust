param dbLocation string
param serverName string
param dbName string
param skuName string = 'Standard_B1ms'
param tier string = 'Burstable'
param geoRedundantBackup string = 'Disabled'
param administratorLogin string
@secure()
param administratorLoginPassword string
param dbSubnetId string
param privateDnsZoneId string
param enableLocks bool = false
param tags object

resource postgresServer 'Microsoft.DBforPostgreSQL/flexibleServers@2023-12-01-preview' = {
  name: serverName
  location: dbLocation
  tags: tags
  sku: {
    name: skuName
    tier: tier
  }
  properties: {
    version: '16'
    administratorLogin: administratorLogin
    administratorLoginPassword: administratorLoginPassword
    storage: {
      storageSizeGB: 32
      autoGrow: 'Disabled'
    }
    backup: {
      backupRetentionDays: 7
      geoRedundantBackup: geoRedundantBackup
    }
    highAvailability: {
      mode: 'Disabled'
    }
    network: {
      delegatedSubnetResourceId: dbSubnetId
      privateDnsZoneArmResourceId: privateDnsZoneId
    }
  }
}

resource appDatabase 'Microsoft.DBforPostgreSQL/flexibleServers/databases@2023-12-01-preview' = {
  parent: postgresServer
  name: dbName
  properties: {
    charset: 'UTF8'
    collation: 'en_US.utf8'
  }
}

resource pgLock 'Microsoft.Authorization/locks@2020-05-01' = if (enableLocks) {
  name: 'lock-postgres-cannot-delete'
  scope: postgresServer
  properties: {
    level: 'CanNotDelete'
    notes: 'Protect primary PostgreSQL Flexible Server from accidental deletion (SEC-8).'
  }
}

output serverId string = postgresServer.id
output serverFqdn string = postgresServer.properties.fullyQualifiedDomainName
output databaseName string = appDatabase.name
