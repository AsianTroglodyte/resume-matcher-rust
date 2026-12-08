param location string
param environment string
param vmSize string = 'Standard_B2pts_v2'
param adminUsername string = 'azureuser'
param sshPublicKey string
param appSubnetId string
param lbBackendPoolId string
param identityId string
param identityClientId string
param keyVaultName string
param storageAccountName string
param appUrl string
param appVersion string = 'init'
param includeCustomData bool = true
param tags object

var zones = ['1', '2']
var cloudInit = '''#cloud-config
package_update: false
write_files:
  - path: /etc/resume-matcher/bootstrap.env
    permissions: '0640'
    content: |
      KEY_VAULT_NAME=__KEY_VAULT_NAME__
      AZURE_STORAGE_ACCOUNT=__STORAGE_ACCOUNT__
      AZURE_STORAGE_CONTAINER=resumes
      AZURE_CLIENT_ID=__CLIENT_ID__
      APP_URL=__APP_URL__
      APP_VERSION=__APP_VERSION__
'''
var renderedCloudInit = replace(
  replace(
    replace(
      replace(
        replace(cloudInit, '__KEY_VAULT_NAME__', keyVaultName),
        '__STORAGE_ACCOUNT__',
        storageAccountName
      ),
      '__CLIENT_ID__',
      identityClientId
    ),
    '__APP_URL__',
    appUrl
  ),
  '__APP_VERSION__',
  appVersion
)

resource nics 'Microsoft.Network/networkInterfaces@2024-05-01' = [for i in range(0, 2): {
  name: 'nic-rm-${environment}-app-0${i + 1}'
  location: location
  tags: tags
  properties: {
    ipConfigurations: [
      {
        name: 'ipconfig1'
        properties: {
          privateIPAllocationMethod: 'Dynamic'
          subnet: {
            id: appSubnetId
          }
          loadBalancerBackendAddressPools: [
            {
              id: lbBackendPoolId
            }
          ]
        }
      }
    ]
  }
}]

resource vms 'Microsoft.Compute/virtualMachines@2024-07-01' = [for i in range(0, 2): {
  name: 'vm-rm-${environment}-app-0${i + 1}'
  location: location
  zones: [zones[i]]
  tags: tags
  identity: {
    type: 'UserAssigned'
    userAssignedIdentities: {
      '${identityId}': {}
    }
  }
  properties: {
    hardwareProfile: {
      vmSize: vmSize
    }
    storageProfile: {
      imageReference: {
        publisher: 'Canonical'
        offer: 'ubuntu-24_04-lts'
        sku: 'server-arm64'
        version: 'latest'
      }
      osDisk: {
        createOption: 'FromImage'
        diskSizeGB: 32
        managedDisk: {
          storageAccountType: 'StandardSSD_LRS'
        }
        deleteOption: 'Delete'
      }
    }
    osProfile: union(
      {
        computerName: 'vm-rm-${environment}-app-0${i + 1}'
        adminUsername: adminUsername
        linuxConfiguration: {
          disablePasswordAuthentication: true
          provisionVMAgent: true
          patchSettings: {
            patchMode: 'AutomaticByPlatform'
            assessmentMode: 'AutomaticByPlatform'
            automaticByPlatformSettings: {
              bypassPlatformSafetyChecksOnUserSchedule: true
            }
          }
          ssh: {
            publicKeys: [
              {
                path: '/home/${adminUsername}/.ssh/authorized_keys'
                keyData: sshPublicKey
              }
            ]
          }
        }
      },
      includeCustomData ? { customData: base64(renderedCloudInit) } : {}
    )
    networkProfile: {
      networkInterfaces: [
        {
          id: nics[i].id
          properties: {
            deleteOption: 'Delete'
          }
        }
      ]
    }
  }
}]

output vmIds array = [for i in range(0, 2): vms[i].id]
output vmNames array = [for i in range(0, 2): vms[i].name]
output vmPrivateIps array = [for i in range(0, 2): nics[i].properties.ipConfigurations[0].properties.privateIPAddress]

resource maintenanceConfig 'Microsoft.Maintenance/maintenanceConfigurations@2023-04-01' = {
  name: 'mc-rm-os-patch-${environment}'
  location: location
  tags: tags
  properties: {
    maintenanceScope: 'InGuestPatch'
    extensionProperties: {
      InGuestPatchMode: 'User'
    }
    maintenanceWindow: {
      startDateTime: '2026-12-13 03:00'
      duration: '02:00'
      timeZone: 'UTC'
      recurEvery: '1Week Sunday'
    }
    installPatches: {
      rebootSetting: 'IfRequired'
      linuxParameters: {
        classificationsToInclude: [
          'Critical'
          'Security'
        ]
      }
    }
  }
}

resource maintenanceAssignments 'Microsoft.Maintenance/configurationAssignments@2023-04-01' = [for i in range(0, 2): {
  name: 'assign-patch-vm-0${i + 1}'
  scope: vms[i]
  location: location
  properties: {
    maintenanceConfigurationId: maintenanceConfig.id
  }
}]
